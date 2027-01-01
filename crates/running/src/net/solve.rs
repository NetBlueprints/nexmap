//! What still works while something is wrong. What the design does not say can be tried both ways:
//! as well as it can be, and as badly. Where both say the same, that is the answer.

use std::collections::HashSet;

use nexmap_engine::health::is_at_provider;
use nexmap_model::DeviceType;

use super::{Goal, Kind, Net, Status, Upset, Want};

/// Which way everything goes that nobody has written down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct World {
    /// Where no cable is drawn and no machine named, the worst is taken.
    pub worst: bool,
    /// And where no load is known.
    pub heavy: bool,
    /// Batteries of which nobody can say how long they last are empty at once: because it is not
    /// written down what they hold, what hangs on them, or both.
    pub short: [bool; 3],
    /// What is only planned is there.
    pub planned: bool,
}

impl World {
    pub fn new(worst: bool, short: bool, planned: bool) -> Self {
        Self { worst, heavy: worst, short: [short; 3], planned }
    }

    /// Takes the one that is `at` of what is not known, from 0 to 4, as another world does.
    pub(crate) fn like(mut self, other: Self, at: usize) -> Self {
        match at {
            0 => self.worst = other.worst,
            1 => self.heavy = other.heavy,
            n => self.short[n - 2] = other.short[n - 2],
        }
        self
    }
}

/// Something that is not written down, and that an answer hangs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Doubt {
    /// Nobody has drawn how this is joined to the rest.
    Cable(usize),
    /// Nobody has said where this service runs.
    Place(usize),
    /// These two are joined on the diagram, and in the racks both are cabled to something else.
    Drawn(usize, usize),
    /// What this gives power to draws more than is written down, and may be too much for it.
    Load(usize),
    /// Something else that this hangs on.
    Other(usize),
}

/// Where something is for the network.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Root {
    Device(usize),
    /// On the internet.
    Outside,
    /// A service of which nobody has said where it runs.
    Unknown,
    /// Somebody who is at no device, and uses things from wherever they can be used.
    Somewhere,
}

/// Which nodes work, after how many steps each of the others stopped, and what it missed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub up: Vec<bool>,
    pub step: Vec<usize>,
    /// The nearest thing that each one that stopped had to have.
    pub because: Vec<Option<usize>>,
    /// For those that stopped only because nobody knows better.
    pub doubt: Vec<Option<Doubt>>,
    /// Every place that a service still runs at, the usual one first.
    pub places: Vec<Vec<Root>>,
}

impl State {
    pub(super) fn on(&self, node: usize) -> bool {
        self.up.get(node).copied().unwrap_or(false)
    }
}

/// What is joined to what over the network at one moment.
#[derive(Clone, Debug, Default)]
pub(super) struct Groups {
    of: Vec<u32>,
    /// The groups with a line to the outside.
    outside: HashSet<u32>,
    /// The same without the VPNs, where there are any.
    near: Option<Near>,
    /// The groups with a way of their own beside a line, by [`Self::by_itself`]: nobody has one over a
    /// VPN.
    ways: HashSet<u32>,
    /// How many devices are in each, by its first.
    pub(super) size: Vec<u32>,
    /// The internet itself is there, whatever becomes of the lines to it.
    has_internet: bool,
}

/// What is joined without the VPNs, and which of that has a line.
#[derive(Clone, Debug, Default)]
struct Near {
    of: Vec<u32>,
    outside: HashSet<u32>,
}

impl Groups {
    /// The group without the VPNs.
    pub(super) fn by_itself(&self, node: usize) -> u32 {
        self.near.as_ref().map_or(self.of(node), |near| near.of.get(node).copied().unwrap_or(u32::MAX))
    }

    /// Whether a line that is drawn is reached.
    pub(super) fn has_line(&self, node: usize) -> bool {
        self.outside.contains(&self.of(node))
    }

    /// Whether there is a way out that leads over no VPN.
    pub(super) fn is_out_by_itself(&self, node: usize) -> bool {
        let own = self.by_itself(node);
        self.ways.contains(&own) || self.near.as_ref().map_or(&self.outside, |n| &n.outside).contains(&own)
    }

    pub(super) fn of(&self, node: usize) -> u32 {
        self.of.get(node).copied().unwrap_or(u32::MAX)
    }

    pub(super) fn is_out(&self, node: usize) -> bool {
        self.has_line(node) || !self.ways.is_empty() && self.ways.contains(&self.by_itself(node))
    }

    pub(super) fn size(&self, node: usize) -> u32 {
        self.size.get(self.of(node) as usize).copied().unwrap_or(0)
    }
}

/// How everything is before anything happens.
#[derive(Clone, Debug, Default)]
pub(super) struct Calm {
    pub up: Vec<bool>,
    pub groups: Groups,
    /// What is joined on paper: over all that is in use, whether it has power or not.
    pub paper: Groups,
    /// What has the internet by itself: the lines, and the clouds that hang on one of them.
    pub outside: Vec<bool>,
    /// The watts on each node.
    pub loads: Vec<Load>,
    /// Where all that is off is so by itself, and not because something else is: what is asked
    /// starts from here, and looks only at what is any different.
    pub start: Option<Start>,
}

/// How everything stands before anything is asked.
#[derive(Clone, Debug)]
pub(super) struct Start {
    state: State,
    now: Moment,
    /// Nothing is off, and nothing is out of reach.
    is_whole: bool,
}

/// The watts that hang on something.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Load {
    /// All that is written down.
    pub watts: f32,
    /// Something is on it of which nobody has written down what it draws.
    pub open: bool,
}

impl Load {
    pub fn is_none(self) -> bool {
        self.watts <= 0. && !self.open
    }
}

/// One moment while trouble runs its course.
#[derive(Clone, Debug)]
pub(crate) struct Moment {
    pub(super) groups: Groups,
    /// Something that passes the network on has failed.
    way_gone: bool,
    /// A machine has failed on which something could run.
    machine_gone: bool,
    /// A line works, or none is drawn.
    line: bool,
    /// Something may have come apart that was joined, other than by leaving it.
    pub(super) is_split: bool,
}

/// What something missed when it stopped.
#[derive(Clone, Copy, Debug, Default)]
struct Missed {
    because: Option<usize>,
    doubt: Option<Doubt>,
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

/// Whether others are reached through it.
fn passes(sort: Option<&DeviceType>) -> bool {
    use DeviceType::*;
    sort.is_some_and(|k| {
        matches!(
            k,
            Router
                | Switch
                | Firewall
                | AccessPoint
                | WirelessController
                | Isp
                | Cloud
                | LoadBalancer
                | Modem
                | SdwanEdge
                | CellularRouter
                | MediaConverter
                | PoeInjector
                | NetworkTap
                | SatelliteTerminal
                | MicrowaveLink
                | BaseStation
                | Dslam
                | Olt
                | Ont
                | OpticalMux
                | WebFirewall
                | InternetGateway
                | NatGateway
                | VpnGateway
                | Vpc
                | CloudSubnet
                | RouteTable
                | SecurityGroup
        )
    })
}

impl Net {
    /// Whether others are reached through a node.
    pub(super) fn passes_on(&self, node: usize) -> bool {
        passes(self.nodes[node].sort.as_ref())
    }

    /// Whether others wait for the network of a node: it passes it on, and to more than one.
    pub fn is_waited_for(&self, node: usize) -> bool {
        let beside = self.leads.iter().filter(|l| !l.power && (l.from == node || l.to == node));
        self.passes_on(node) && beside.count() > 1
    }

    /// What is ready for each world.
    pub(super) fn calm_of(&self, world: World) -> &Calm {
        // Where nothing is planned, that world is like the other.
        let at = usize::from(world.planned && self.calm.len() > 2) * 2 + usize::from(world.worst);
        &self.calm[at.min(self.calm.len() - 1)]
    }

    /// Finds how everything is before anything happens, in each world.
    pub(super) fn settle(&mut self) {
        self.calm = vec![Calm::default()];
        self.is_settled = false;
        let mut all: Vec<Calm> = Vec::with_capacity(4);
        for (planned, worst) in [(false, false), (false, true), (true, false), (true, true)] {
            if planned && !self.has_planned {
                break;
            }
            if worst && self.doubtful.is_empty() {
                all.extend(all.last().cloned());
                continue;
            }
            let world = World::new(worst, false, planned);
            let upset = Upset { world, ..Upset::default() };
            let state = self.solve_in(&upset);
            let groups = self.groups(&state, &upset);
            let outside = self.find_outside(&state, world);
            let loads = self.loads(&upset, &state);
            let up = (0..self.nodes.len()).map(|n| !self.is_absent(n, world)).collect();
            let paper = self.groups(
                &State { up, ..State::default() },
                &Upset { world: World { worst: false, ..world }, ..Upset::default() },
            );
            all.push(Calm { loads, up: state.up, groups, paper, outside, start: None });
        }
        self.calm = all;
        self.is_settled = true;
        for at in 0..self.calm.len() {
            let world = World::new(at % 2 == 1, false, at >= 2);
            self.calm[at].start = match world.worst && self.doubtful.is_empty() {
                true => self.calm[at - 1].start.clone(),
                false => {
                    let (state, mut now, steps) = self.steps(&Upset { world, ..Upset::default() }, true);
                    now.is_split = false;
                    (steps < 3 && state.up == self.calm[at].up).then_some(Start {
                        state,
                        now,
                        is_whole: steps < 2,
                    })
                }
            };
        }
        self.rest = self.solve(&Upset::default());
    }

    /// Whether something stands at a provider, such as a cloud, beside the line that is drawn. In a
    /// design without a line a cloud is the line.
    pub(crate) fn is_cloud(&self, node: usize) -> bool {
        self.nodes[node].sort.as_ref().is_some_and(is_at_provider) && self.nodes[node].kind != Kind::Line
    }

    /// What has the internet by itself. A cloud that hangs on a device of ours has not: our way to
    /// it leads over our line all the same.
    fn find_outside(&self, state: &State, world: World) -> Vec<bool> {
        let mut out: Vec<bool> = (0..self.nodes.len()).map(|_| false).collect();
        let mut stack: Vec<usize> = self.lines.iter().copied().filter(|l| state.on(*l)).collect();
        while let Some(at) = stack.pop() {
            if std::mem::replace(&mut out[at], true) {
                continue;
            }
            for (_, lead) in self.leads.iter().enumerate().filter(|(i, l)| {
                !l.power && (l.from == at || l.to == at) && !(world.worst && self.doubtful.contains(i))
            }) {
                let to = if lead.from == at { lead.to } else { lead.from };
                if self.is_cloud(to) && state.on(to) {
                    stack.push(to);
                }
            }
        }
        out
    }

    /// Whether what is on a device can use the internet now. A cloud is on it itself, while there is
    /// any internet.
    fn has_internet(&self, node: usize, now: &Groups) -> bool {
        now.has_internet && self.is_cloud(node) || now.is_out(node)
    }

    /// Whether one device gets at another over what is drawn. The way to a cloud beside the line
    /// leads over the line, for all that has one. A way through it is as it is drawn.
    fn gets_at(&self, from: usize, to: usize, calm: &Calm, now: &Groups) -> bool {
        let beside = self.is_cloud(to) && !calm.outside.get(to).is_some_and(|o| *o);
        let over_the_line = beside && from != to && calm.groups.is_out(from);
        now.of(from) == now.of(to) && (!over_the_line || self.has_internet(from, now))
    }

    /// Whether each node works before anything happens, in one world.
    pub(crate) fn before_it(&self, world: World) -> &[bool] {
        &self.calm_of(world).up
    }

    /// Where a service usually is.
    pub fn usual_place(&self, service: usize) -> Option<Root> {
        // One whose usual machine is off, or not there yet, is where it can be now.
        let now = self.rest.places.get(service).and_then(|p| p.first());
        now.or(self.first.get(service)?.first()).copied()
    }

    /// Whether anything is missing in the design that an answer could hang on.
    pub(super) fn find_open(&mut self) {
        let unknown = |n: &usize| self.first[*n].contains(&Root::Unknown);
        // From everywhere it can be, and to everywhere that can be.
        let is_drawn = |own: usize| {
            let wants = self.wants[own].iter().flat_map(|w| &w.any);
            wants.into_iter().all(|goal| self.ways_to(own, *goal).iter().all(|way| *way))
        };
        let has_door = |n: &usize| self.through[*n].is_some();
        let loads = || {
            let open = |n: &super::Node| matches!(n.kind, Kind::Gear { watts: None, .. });
            !self.rated.is_empty() && self.nodes.iter().any(open)
        };
        self.is_open = !self.doubtful.is_empty()
            || self.order.iter().any(|n| unknown(n) || has_door(n) || !is_drawn(*n))
            || loads();
    }

    pub(super) fn is_absent(&self, node: usize, world: World) -> bool {
        match self.status[node] {
            Status::InUse => false,
            Status::Planned => !world.planned,
            Status::Out => true,
        }
    }

    /// Whether a lead is in, as far as it counts in this world.
    pub(super) fn counts(&self, lead: usize, upset: &Upset) -> bool {
        !upset.pulled.contains(&lead) && !(upset.world.worst && self.doubtful.contains(&lead))
    }

    /// What is joined, over all ways that are there in this world.
    pub(super) fn groups(&self, state: &State, upset: &Upset) -> Groups {
        let join = |tunnels: bool| {
            let mut of: Vec<u32> = (0..self.nodes.len() as u32).collect();
            for (i, lead) in self.leads.iter().enumerate().filter(|(_, l)| !l.power) {
                let counts = self.counts(i, upset) && (tunnels || !self.tunnels.contains(&i));
                if counts && state.on(lead.from) && state.on(lead.to) {
                    let (a, b) = (first_of(&mut of, lead.from), first_of(&mut of, lead.to));
                    of[a.max(b)] = a.min(b) as u32;
                }
            }
            for at in 0..of.len() {
                of[at] = first_of(&mut of, at) as u32;
            }
            of
        };
        let of = join(true);
        let near = (!self.tunnels.is_empty()).then(|| join(false));
        // Where the internet itself is gone, no cloud has it either.
        let has_it = |n: &usize| match self.nodes[*n].kind {
            Kind::Line => self.lines.contains(n),
            _ => self.is_settled && !upset.no_internet && self.calm_of(upset.world).outside[*n],
        };
        let lines: Vec<usize> = (0..of.len()).filter(|n| state.on(*n) && has_it(n)).collect();
        let outside = lines.iter().map(|n| of[*n]).collect();
        let own = self.own_ways.iter().copied().filter(|n| state.on(*n) && !upset.no_internet);
        let ways = own.map(|n| near.as_ref().unwrap_or(&of)[n]).collect();
        let near = near.map(|of| Near { outside: lines.iter().map(|n| of[*n]).collect(), of });
        let mut size = vec![0; of.len()];
        for (i, node) in self.nodes.iter().enumerate().filter(|(i, _)| state.on(*i)) {
            if matches!(node.kind, Kind::Gear { .. } | Kind::Line) {
                size[of[i] as usize] += 1;
            }
        }
        Groups { of, outside, near, ways, size, has_internet: !upset.no_internet }
    }

    pub(crate) fn moment(&self, state: &State, upset: &Upset) -> Moment {
        let calm = self.calm_of(upset.world);
        let (mut way_gone, mut machine_gone) = (false, false);
        for (i, node) in self.nodes.iter().enumerate() {
            if !self.is_settled || !calm.up[i] || state.up[i] {
                continue;
            }
            match node.kind {
                Kind::Line => way_gone = true,
                Kind::Gear { .. } if passes(node.sort.as_ref()) => way_gone = true,
                Kind::Gear { .. } | Kind::Ups { .. } | Kind::Strip => machine_gone = true,
                _ => {}
            }
        }
        // A line that is only planned, or out of use, says nothing of how it is reached now.
        let mut lines = self.lines.iter().filter(|l| !self.is_absent(**l, upset.world)).peekable();
        let line = !upset.no_internet && (lines.peek().is_none() || lines.any(|l| state.on(*l)));
        Moment { groups: self.groups(state, upset), way_gone, machine_gone, line, is_split: true }
    }

    /// The same after these have stopped, from how it was before that.
    fn moment_after(&self, mut now: Moment, failed: &[usize], state: &State, upset: &Upset) -> Moment {
        if !failed.iter().all(|n| self.is_leaf(*n, failed, state, upset)) {
            return self.moment(state, upset);
        }
        let calm = self.calm_of(upset.world);
        for node in failed {
            let own = &self.nodes[*node];
            let is_gear = matches!(own.kind, Kind::Gear { .. });
            let is_device = matches!(own.kind, Kind::Gear { .. } | Kind::Ups { .. } | Kind::Strip);
            if self.is_settled && is_device && calm.up[*node] {
                now.way_gone |= passes(own.sort.as_ref());
                now.machine_gone |= !passes(own.sort.as_ref());
            }
            // Nobody else is in the group of one that is off.
            let groups = &mut now.groups;
            groups.size[groups.of[*node] as usize] -= u32::from(is_gear);
            groups.of[*node] = (self.nodes.len() + node) as u32;
            if let Some(near) = &mut groups.near {
                near.of[*node] = (self.nodes.len() + node) as u32;
            }
        }
        now
    }

    /// Whether nothing else is joined over a node, and it has no internet for others.
    fn is_leaf(&self, node: usize, failed: &[usize], state: &State, upset: &Upset) -> bool {
        let mut beside = self.wires[node].iter().filter_map(|i| {
            let lead = &self.leads[*i];
            let other = if lead.from == node { lead.to } else { lead.from };
            let counts = !upset.pulled.contains(i) && !(upset.world.worst && self.doubtful.contains(i));
            (counts && (state.on(other) || failed.contains(&other))).then_some(other)
        });
        let first = beside.next();
        self.nodes[node].kind != Kind::Line
            && !self.own_ways.contains(&node)
            && !self.calm_of(upset.world).outside.get(node).is_some_and(|o| *o)
            && beside.all(|other| Some(other) == first)
    }

    /// Whether one place reaches another. `worst` says what to take of what nobody has drawn.
    fn joined(&self, a: Root, b: Root, upset: &Upset, now: &Moment, worst: bool) -> bool {
        let own = self.calm_of(upset.world);
        let calm = &own.groups;
        let maybe = !worst || !now.way_gone;
        match (a, b) {
            (Root::Outside, Root::Outside) => true,
            // How they are joined themselves is written nowhere, and makes nothing doubtful. A
            // machine that has nobody left to talk to is out of their reach too.
            (Root::Somewhere, Root::Outside) | (Root::Outside, Root::Somewhere) => now.line,
            (Root::Somewhere, Root::Device(d)) | (Root::Device(d), Root::Somewhere) => {
                let is_near = !self.is_settled || calm.size(d) < 2 || now.groups.size(d) > 1;
                // Somebody else's cloud is reached over the internet from anywhere.
                is_near && (!self.is_cloud(d) || now.line)
            }
            (Root::Somewhere, _) | (_, Root::Somewhere) => true,
            (Root::Device(a), Root::Device(b)) => {
                let is_drawn = self.gets_at(a, b, own, &now.groups) && self.gets_at(b, a, own, &now.groups);
                is_drawn || !self.is_settled || calm.of(a) != calm.of(b) && maybe
            }
            (Root::Device(d), Root::Outside) | (Root::Outside, Root::Device(d)) => {
                let out = self.has_internet(d, &now.groups) && !upset.no_internet;
                out || (!self.is_settled || !calm.is_out(d)) && now.line && maybe
            }
            (Root::Unknown, Root::Outside) | (Root::Outside, Root::Unknown) => now.line && maybe,
            (Root::Unknown, _) | (_, Root::Unknown) => maybe,
        }
    }

    /// Services that go on, on nothing but the internet or a cloud beside the line, that something
    /// here reached before and nothing here reaches now.
    pub(crate) fn away(&self, state: &State, now: &Moment, upset: &Upset) -> Vec<usize> {
        let is_there = |at: &Root| match at {
            Root::Outside => true,
            Root::Device(d) => self.is_cloud(*d),
            _ => false,
        };
        let is_out = |n: &usize| {
            let places = &state.places[*n];
            state.on(*n) && !places.is_empty() && places.iter().all(is_there)
        };
        let all: Vec<usize> = self.services.iter().map(|s| s.node).filter(is_out).collect();
        if all.is_empty() {
            return all;
        }
        let rest = Upset { world: upset.world, ..Upset::default() };
        let (before, then) = self.solve_with(&rest);
        let is_reached = |n: usize, state: &State, upset: &Upset, now: &Moment| {
            let from = |d: &usize| {
                let to = |at: &Root| self.joined(Root::Device(*d), *at, upset, now, upset.world.worst);
                state.on(*d) && state.places[n].iter().any(to)
            };
            self.ours.iter().any(from)
        };
        let is_lost = |n: &usize| is_reached(*n, &before, &rest, &then) && !is_reached(*n, state, upset, now);
        all.into_iter().filter(is_lost).collect()
    }

    /// Whether something is reached over what is drawn, before anything happens.
    pub(super) fn is_drawn(&self, own: usize, goal: Goal) -> bool {
        self.ways_to(own, goal).contains(&true)
    }

    /// From each place to each other one, whether a way is drawn.
    fn ways_to(&self, own: usize, goal: Goal) -> Vec<bool> {
        let groups = &self.calm[0].groups;
        let is_person = matches!(self.nodes[own].kind, Kind::Person(_));
        let from: Vec<Root> = match self.hosts[own].as_slice() {
            [] if is_person => vec![Root::Somewhere],
            seats if is_person => seats.iter().map(|d| Root::Device(*d)).collect(),
            _ => self.first[own].clone(),
        };
        let joined = |a: Root, b: Root| match (a, b) {
            (Root::Device(a), Root::Device(b)) => groups.of(a) == groups.of(b),
            (Root::Device(d), Root::Outside) | (Root::Outside, Root::Device(d)) => {
                self.has_internet(d, groups)
            }
            (_, Root::Outside) | (Root::Outside, _) => !self.lines.is_empty(),
            _ => true,
        };
        let to: Vec<Root> = match goal {
            Goal::Device(n) => vec![Root::Device(n)],
            Goal::Service(n) => self.first[n].clone(),
            Goal::Outside => vec![Root::Outside],
        };
        from.iter().flat_map(|a| to.iter().map(|b| joined(*a, *b)).collect::<Vec<_>>()).collect()
    }

    fn is_met(
        &self,
        from: &[Root],
        goal: Goal,
        state: &State,
        upset: &Upset,
        now: &Moment,
        worst: bool,
    ) -> bool {
        let to = |b: Root| from.iter().any(|a| self.joined(*a, b, upset, now, worst));
        match goal {
            Goal::Device(n) => state.on(n) && to(Root::Device(n)),
            // One whose machine has just failed stops a step later, and is what is missed then.
            Goal::Service(n) => {
                let is_dead = |b: &Root| matches!(b, Root::Device(d) if !state.on(*d));
                state.on(n) && state.places[n].iter().any(|b| is_dead(b) || to(*b))
            }
            Goal::Outside => !upset.no_internet && to(Root::Outside),
        }
    }

    /// Whether somebody can open what they use: the way in may lead through something else.
    fn is_open(&self, goal: Goal, state: &State, upset: &Upset, now: &Moment, worst: bool) -> bool {
        let Goal::Service(n) = goal else { return true };
        let Some(door) = self.through[n] else { return true };
        let joined = |a: &Root| state.places[door].iter().any(|b| self.joined(*a, *b, upset, now, worst));
        state.on(door) && state.places[n].iter().any(joined)
    }

    /// Whether a need is met from one of these places. If not, what is missed, and what nobody
    /// has written down if that is all there is to it.
    fn has(
        &self,
        node: usize,
        from: &[Root],
        want: &Want,
        state: &State,
        upset: &Upset,
        now: &Moment,
    ) -> Result<(), Missed> {
        let is_person = matches!(self.nodes[node].kind, Kind::Person(_));
        let met = |goal: Goal, worst: bool| {
            self.is_met(from, goal, state, upset, now, worst)
                && (!is_person || self.is_open(goal, state, upset, now, worst))
        };
        let enough = |worst: bool| want.any.iter().filter(|g| met(**g, worst)).count() >= want.least;
        let worst = upset.world.worst;
        if enough(worst) {
            return Ok(());
        }
        // Only out of reach because nobody has written down how it is reached.
        let doubtful = worst && enough(false);
        let missed = want.any.iter().copied().find(|g| !met(*g, worst) && (!doubtful || met(*g, false)));
        let doubt = missed.filter(|_| doubtful).map(|goal| match goal {
            // It is reached, and what it is opened through may not be, or not reach it.
            Goal::Service(n) if is_person && self.is_met(from, goal, state, upset, now, worst) => {
                let door = self.through[n].unwrap_or(n);
                self.doubt_of(door, &state.places[door], goal, state, upset)
            }
            _ => self.doubt_of(node, from, goal, state, upset),
        });
        let because = missed.and_then(|goal| match goal {
            // It runs, and what it is opened through does not.
            Goal::Service(n) if is_person && self.is_met(from, goal, state, upset, now, worst) => {
                self.through[n].or(Some(n))
            }
            Goal::Device(n) | Goal::Service(n) => Some(n),
            Goal::Outside => self.lines.first().copied(),
        });
        Err(Missed { because, doubt })
    }

    /// Of a service and what it runs on, the one of which nobody has said where it runs.
    fn placeless(&self, service: usize) -> usize {
        let mut at = service;
        while let Some(under) = self.hosts[at].iter().find(|h| self.first[**h].contains(&Root::Unknown)) {
            at = *under;
        }
        at
    }

    /// What nobody has written down about the way from one of these places to something.
    fn doubt_of(&self, node: usize, from: &[Root], goal: Goal, state: &State, upset: &Upset) -> Doubt {
        // Where it runs itself decides about all that it reaches.
        if from.contains(&Root::Unknown) {
            return Doubt::Place(self.placeless(node));
        }
        let to: Vec<Root> = match goal {
            Goal::Device(n) => vec![Root::Device(n)],
            Goal::Service(n) if state.places[n].contains(&Root::Unknown) => {
                return Doubt::Place(self.placeless(n));
            }
            Goal::Service(n) => state.places[n].clone(),
            Goal::Outside => vec![Root::Outside],
        };
        // What is out of use, or only planned, is not where anything is missing.
        let is_there = |r: &&Root| !matches!(r, Root::Device(d) if self.is_absent(*d, upset.world));
        let from: Vec<Root> = from.iter().filter(is_there).copied().collect();
        let to: Vec<Root> = to.iter().filter(is_there).copied().collect();
        let calm = &self.calm_of(upset.world).groups;
        let usual = &self.calm_of(World { worst: false, ..upset.world }).groups;
        // Joined on the diagram, but not in the racks.
        for (a, b) in from.iter().flat_map(|a| to.iter().map(move |b| (*a, *b))) {
            let is_drawn = match (a, b) {
                (Root::Device(a), Root::Device(b)) => usual.of(a) == usual.of(b),
                (Root::Device(d), Root::Outside) | (Root::Outside, Root::Device(d)) => usual.is_out(d),
                _ => false,
            };
            let between = |i: &&usize| {
                let lead = &self.leads[**i];
                is_drawn && calm.of(lead.from) != calm.of(lead.to)
            };
            if let Some(lead) = self.doubtful.iter().filter(between).min().map(|i| &self.leads[*i]) {
                return Doubt::Drawn(lead.from, lead.to);
            }
        }
        // Of the two, the one that stands alone is the one without a cable.
        let device = |r: &Root| if let Root::Device(d) = r { Some(*d) } else { None };
        let ends = to.iter().chain(&from).filter_map(device);
        let alone = ends.min_by_key(|d| (calm.is_out(*d), calm.size(*d)));
        // Where the way is drawn, over something without power, no cable is missing.
        let paper = &self.calm_of(upset.world).paper;
        let joined = |a: &Root, b: &Root| match (*a, *b) {
            (Root::Device(a), Root::Device(b)) => paper.of(a) == paper.of(b),
            (Root::Device(d), Root::Outside) | (Root::Outside, Root::Device(d)) => paper.is_out(d),
            _ => false,
        };
        let is_drawn = from.iter().any(|a| to.iter().any(|b| joined(a, b)));
        alone.map_or(Doubt::Other(node), |d| if is_drawn { Doubt::Other(d) } else { Doubt::Cable(d) })
    }

    /// Whether something that works is not joined to this, not even over what has no power.
    pub(crate) fn is_apart(&self, node: usize) -> bool {
        let world = World::new(false, false, self.status[node] == Status::Planned);
        let calm = self.calm_of(world);
        let counts = |n: &usize| calm.up[*n] && matches!(self.nodes[*n].kind, Kind::Gear { .. } | Kind::Line);
        (0..self.nodes.len()).filter(counts).any(|n| calm.paper.of(n) != calm.paper.of(node))
    }

    /// Whether gear still works, and if not, what it missed.
    fn stands(&self, node: usize, state: &State, upset: &Upset) -> Result<(), Missed> {
        let gone = |because| Err(Missed { because, doubt: None });
        if upset.broken.contains(&node)
            || upset.tripped.contains(&node)
            || self.dark.contains(&node)
            || self.is_absent(node, upset.world)
        {
            return gone(None);
        }
        let powered = || {
            let live = |i: &&usize| !upset.pulled.contains(i) && state.on(self.leads[**i].from);
            let feeds = &self.feeds[node];
            if feeds.iter().filter(live).count() >= self.supplies[node] {
                return Ok(());
            }
            gone(feeds.iter().find(|i| !live(i)).map(|i| self.leads[*i].from))
        };
        match &self.nodes[node].kind {
            Kind::Mains | Kind::Line | Kind::Service(_) | Kind::Person(_) => Ok(()),
            Kind::Strip => powered(),
            Kind::Ups { .. } if !upset.empty.contains(&node) => Ok(()),
            Kind::Ups { .. } => powered(),
            Kind::Gear { own_battery, .. } => match self.twin.get(&node) {
                Some(own) if state.on(*own) => Ok(()),
                Some(own) => gone(Some(*own)),
                None if *own_battery => Ok(()),
                None => powered(),
            },
        }
    }

    /// Whether a service still does its work at a place.
    fn runs_at(
        &self,
        node: usize,
        at: Root,
        state: &State,
        upset: &Upset,
        now: &Moment,
    ) -> Result<(), Missed> {
        let gone = |because, doubt| Err(Missed { because, doubt });
        if upset.broken.contains(&node) || self.is_absent(node, upset.world) {
            return gone(None, None);
        }
        let hosts = &self.hosts[node];
        let outside = self.outside[node].is_some();
        if hosts.is_empty() && !outside {
            if upset.world.worst && (now.way_gone || now.machine_gone) {
                return gone(None, Some(Doubt::Place(node)));
            }
        } else {
            let has = |host: &usize| match self.nodes[*host].kind {
                Kind::Service(_) => state.places[*host].contains(&at),
                _ => at == Root::Device(*host) && state.on(*host),
            };
            let out = at == Root::Outside && outside && !upset.no_internet;
            if !out && !hosts.iter().any(has) {
                // The one that was there, or what that is on.
                let was = |h: &&usize| at == Root::Device(**h) || self.first[**h].contains(&at);
                return gone(hosts.iter().find(was).or(hosts.first()).copied(), None);
            }
        }
        for want in self.wants[node].iter().filter(|w| !w.optional) {
            self.has(node, &[at], want, state, upset, now)?;
        }
        Ok(())
    }

    fn person_goes_on(&self, node: usize, state: &State, upset: &Upset, now: &Moment) -> Result<(), Missed> {
        let seats = &self.hosts[node];
        let from = self.seats(node, state);
        if from.is_empty() || upset.broken.contains(&node) {
            return Err(Missed { because: seats.first().copied(), doubt: None });
        }
        for want in self.wants[node].iter().filter(|w| !w.optional) {
            self.has(node, &from, want, state, upset, now)?;
        }
        Ok(())
    }

    /// Where somebody can still use things from. Any of their devices will do.
    fn seats(&self, node: usize, state: &State) -> Vec<Root> {
        let seats = &self.hosts[node];
        if seats.is_empty() {
            return vec![Root::Somewhere];
        }
        seats.iter().filter(|d| state.on(**d)).map(|d| Root::Device(*d)).collect()
    }

    /// Lets trouble run its course until nothing more stops, a step at a time, so that the order
    /// things stop in is the order they really would. What is only planned is asked about as if
    /// it were there, and nothing else counts on it.
    pub fn solve(&self, upset: &Upset) -> State {
        let state = self.solve_in(upset);
        if !self.has_planned || upset.world.planned {
            return state;
        }
        let world = World { planned: true, ..upset.world };
        let mut then = self.solve_in(&Upset { world, ..upset.clone() });
        let mut state = state;
        for i in (0..self.nodes.len()).filter(|i| self.status[*i] == Status::Planned) {
            (state.up[i], state.step[i]) = (then.up[i], then.step[i]);
            (state.because[i], state.doubt[i]) = (then.because[i], then.doubt[i]);
            state.places[i] = std::mem::take(&mut then.places[i]);
        }
        state
    }

    /// The same, and what gives out because too much is on it has done so. The watts on each node
    /// are those then, and every UPS is one that lives on its battery: what is only planned
    /// feeds none.
    pub(crate) fn course(&self, upset: &mut Upset) -> (State, Vec<Load>, Vec<usize>) {
        loop {
            let state = self.solve_in(upset);
            let loads = self.loads(upset, &state);
            let more = self.too_much(upset, &state, &loads);
            if more.is_empty() {
                let used = self.on_battery(upset, &state);
                let state = if self.has_planned { self.solve(upset) } else { state };
                return (state, loads, used);
            }
            upset.tripped.extend(more.into_iter().map(|m| m.0));
        }
    }

    /// The same in one world.
    pub(crate) fn solve_in(&self, upset: &Upset) -> State {
        self.steps(upset, false).0
    }

    /// The same, and how the network is then.
    pub(crate) fn solve_with(&self, upset: &Upset) -> (State, Moment) {
        let (state, now, _) = self.steps(upset, false);
        (state, now)
    }

    /// Looks only at what leans on something that has changed, or at everything after each step,
    /// which is slow and gives the same.
    fn steps(&self, upset: &Upset, everything: bool) -> (State, Moment, usize) {
        let n = self.nodes.len();
        // Without a battery that is empty or a cable that is out, only what is broken itself can stop
        // first. With one, that holds where nothing was off before.
        let is_plain = upset.pulled.is_empty() && upset.empty.is_empty() && !upset.no_internet;
        let start = self.is_settled.then(|| self.calm_of(upset.world).start.as_ref()).flatten();
        let start = start.filter(|s| !everything && (is_plain || s.is_whole));
        let (mut state, mut now, mut look) = match start {
            Some(start) => {
                let mut look: Vec<usize> = upset.broken.iter().chain(&upset.tripped).copied().collect();
                look.extend(&upset.empty);
                look.extend(upset.pulled.iter().filter_map(|l| self.leads.get(*l)).map(|l| l.to));
                let is_cut = upset.no_internet
                    || upset.pulled.iter().any(|l| self.leads.get(*l).is_some_and(|l| !l.power));
                if is_cut {
                    look.extend(&self.order);
                }
                look.retain(|i| *i < n);
                look.sort_unstable();
                look.dedup();
                let now = if is_cut { self.moment(&start.state, upset) } else { start.now.clone() };
                (start.state.clone(), now, look)
            }
            None => {
                let state = State {
                    up: vec![true; n],
                    step: vec![0; n],
                    because: vec![None; n],
                    doubt: vec![None; n],
                    places: self.first.clone(),
                };
                let now = self.moment(&state, upset);
                (state, now, (0..n).collect())
            }
        };
        // Every step takes a node or a place away, so it ends.
        let mut steps = 0;
        for step in 1.. {
            steps = step;
            let mut failing: Vec<(usize, Missed)> = Vec::new();
            let mut left: Vec<(usize, Vec<Root>)> = Vec::new();
            for node in look.drain(..).filter(|i| state.up[*i]) {
                let stands = match self.nodes[node].kind {
                    Kind::Service(_) => {
                        let places = &state.places[node];
                        let mut first = None;
                        let mut stay = Vec::with_capacity(places.len());
                        for at in places {
                            match self.runs_at(node, *at, &state, upset, &now) {
                                Ok(()) => stay.push(*at),
                                Err(missed) => first = first.or(Some(missed)),
                            }
                        }
                        let is_gone = stay.is_empty();
                        if stay.len() < places.len() {
                            left.push((node, stay));
                        }
                        if is_gone { Err(first.unwrap_or_default()) } else { Ok(()) }
                    }
                    Kind::Person(_) => self.person_goes_on(node, &state, upset, &now),
                    _ => self.stands(node, &state, upset),
                };
                if let Err(missed) = stands {
                    failing.push((node, missed));
                }
            }
            if failing.is_empty() && left.is_empty() {
                break;
            }
            let mut joins: Vec<usize> = Vec::new();
            for (node, missed) in &failing {
                state.up[*node] = false;
                state.step[*node] = step;
                (state.because[*node], state.doubt[*node]) = (missed.because, missed.doubt);
                if !matches!(self.nodes[*node].kind, Kind::Service(_) | Kind::Person(_)) {
                    joins.push(*node);
                }
            }
            let changed = failing.iter().map(|f| f.0).chain(left.iter().map(|l| l.0));
            look.extend(changed.flat_map(|n| &self.leaning[n]));
            for (node, places) in left {
                state.places[node] = places;
            }
            if !joins.is_empty() {
                now = match everything {
                    true => self.moment(&state, upset),
                    false => self.moment_after(now, &joins, &state, upset),
                };
                look.extend(&self.order);
            }
            if everything {
                look.extend(0..n);
            }
            look.sort_unstable();
            look.dedup();
        }
        (state, now, steps)
    }

    #[cfg(test)]
    pub(super) fn step_by_step(&self, upset: &Upset) -> State {
        self.steps(upset, true).0
    }

    /// What goes on, but without something that it does better with, or with none to spare
    /// of what it had two of.
    pub(crate) fn reduced(&self, upset: &Upset, state: &State, now: &Moment) -> Vec<usize> {
        let is_less = |node: &usize| {
            if self.wants[*node].is_empty() {
                return false;
            }
            let from = match self.nodes[*node].kind {
                Kind::Person(_) => self.seats(*node, state),
                _ => state.places[*node].clone(),
            };
            self.wants[*node].iter().any(|want| {
                let met = |g: &&Goal| self.is_met(&from, **g, state, upset, now, false);
                let met = want.any.iter().filter(met).count();
                met < want.any.len() && met <= want.least
            })
        };
        let up = self.spare.iter().copied().filter(|n| state.up[*n]);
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

    /// The watts that each node gives on or uses, in a state. What has several supplies
    /// takes the same from each that works.
    pub fn loads(&self, upset: &Upset, state: &State) -> Vec<Load> {
        let n = self.nodes.len();
        let own = |i: usize| match self.nodes[i].kind {
            Kind::Gear { watts, .. } if state.up[i] => {
                Load { watts: watts.unwrap_or(0.), open: watts.is_none() }
            }
            _ => Load::default(),
        };
        let mut loads: Vec<Load> = (0..n).map(own).collect();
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
                    loads[from].watts += loads[at].watts / count as f32;
                    loads[from].open |= loads[at].open;
                }
                left[from] -= 1;
                if left[from] == 0 {
                    next.push(from);
                }
            }
        }
        loads
    }

    /// The part of what one node takes that comes over another.
    fn share(&self, node: usize, over: usize, up: &[bool], pulled: &HashSet<usize>) -> f32 {
        if node == over {
            return 1.;
        }
        let live = |i: &&usize| !pulled.contains(i) && up[self.leads[**i].from];
        let from: Vec<usize> = self.feeds[node].iter().filter(live).map(|i| self.leads[*i].from).collect();
        from.iter().map(|from| self.share(*from, over, up, pulled)).sum::<f32>() / from.len().max(1) as f32
    }

    /// What nobody knows the watts of, and has its power in another way than before: something above
    /// it has stopped, or is there again. Only of these can more hang on anything.
    fn fed_anew(&self, upset: &Upset, state: &State) -> Vec<usize> {
        let before = &self.calm_of(upset.world).up;
        let mut next: Vec<usize> =
            self.givers.iter().copied().filter(|n| state.up[*n] != before[*n]).collect();
        let mut out: HashSet<usize> = HashSet::new();
        next = next
            .iter()
            .flat_map(|n| &self.gives[*n])
            .chain(&upset.pulled)
            .filter_map(|l| Some(self.leads.get(*l)?.to))
            .collect();
        while let Some(at) = next.pop() {
            if out.insert(at) {
                next.extend(self.gives[at].iter().map(|l| self.leads[*l].to));
            }
        }
        let is_open = |i: &usize| matches!(self.nodes[*i].kind, Kind::Gear { watts: None, .. });
        out.into_iter().filter(|i| state.up[*i] && is_open(i)).collect()
    }

    /// Whether more hangs on a node than before, of those.
    fn gets_more(&self, node: usize, anew: &[usize], upset: &Upset, state: &State) -> bool {
        let before = &self.calm_of(upset.world).up;
        anew.iter().any(|i| {
            let now = self.share(*i, node, &state.up, &upset.pulled);
            now > self.share(*i, node, before, &HashSet::new()) + 1e-6
        })
    }

    /// What gives out now because more hangs on it than it is made for, and whether that is only
    /// feared. A rating that nobody has written down stops nothing.
    pub(crate) fn too_much(&self, upset: &Upset, state: &State, loads: &[Load]) -> Vec<(usize, bool)> {
        if self.rated.is_empty() {
            return Vec::new();
        }
        let calm = &self.calm_of(upset.world).loads;
        let on = self.on_battery(upset, state);
        let anew = if upset.world.heavy { self.fed_anew(upset, state) } else { Vec::new() };
        let mut out = Vec::new();
        for (node, rated) in &self.rated {
            let (node, load) = (*node, loads[*node]);
            if !state.up[node] || load.is_none() {
                continue;
            }
            let more = load.watts > calm[node].watts + 1e-3 || on.contains(&node);
            if more && load.watts > rated + 1e-2 {
                out.push((node, false));
            } else if upset.world.heavy && load.open && (more || self.gets_more(node, &anew, upset, state)) {
                out.push((node, true));
            }
        }
        out
    }

    /// Whether nothing can have more on it than before, and no battery is in use: all that gives power
    /// gives it as it did.
    pub(crate) fn is_fed_as_before(&self, upset: &Upset, state: &State) -> bool {
        let before = &self.calm_of(upset.world).up;
        upset.pulled.is_empty()
            && upset.empty.is_empty()
            && self.givers.iter().all(|n| state.up[*n] == before[*n])
            && self.on_battery(upset, state).is_empty()
    }

    /// Whether more is on it than it is made for, before anything fails.
    pub fn is_overloaded(&self, node: usize) -> bool {
        let rated = self.rated.iter().find(|r| r.0 == node);
        rated.is_some_and(|(_, rated)| self.calm[0].loads[node].watts > rated + 1e-2)
    }

    /// Every UPS that lives on its battery.
    pub fn on_battery(&self, upset: &Upset, state: &State) -> Vec<usize> {
        let fed = |ups: usize| {
            self.feeds[ups].iter().any(|i| !upset.pulled.contains(i) && state.on(self.leads[*i].from))
        };
        // One that nothing hangs on is listed too.
        (0..self.nodes.len())
            .filter(|i| matches!(self.nodes[*i].kind, Kind::Ups { .. }) && state.on(*i) && !fed(*i))
            .collect()
    }
}
