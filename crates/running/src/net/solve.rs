//! What still works while something is wrong. What the design does not say can be tried both ways:
//! as well as it can be, and as badly. Where both say the same, that is the answer.

use std::collections::{HashMap, HashSet};

use nexmap_model::DeviceType;

use super::{Goal, Kind, Net, Status, Upset, Want};

/// Which way everything goes that nobody has written down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct World {
    /// Where no cable is drawn, no machine named and no load known, the worst is taken.
    pub worst: bool,
    /// Batteries of which nobody can say how long they last are empty at once.
    pub short: bool,
    /// What is only planned is there.
    pub planned: bool,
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
    /// How many devices are in each, by its first.
    size: Vec<u32>,
}

impl Groups {
    pub(super) fn of(&self, node: usize) -> u32 {
        self.of.get(node).copied().unwrap_or(u32::MAX)
    }

    pub(super) fn is_out(&self, node: usize) -> bool {
        self.outside.contains(&self.of(node))
    }

    fn size(&self, node: usize) -> u32 {
        self.size.get(self.of(node) as usize).copied().unwrap_or(0)
    }
}

/// How everything is before anything happens.
#[derive(Clone, Debug, Default)]
pub(super) struct Calm {
    pub up: Vec<bool>,
    pub groups: Groups,
    /// The watts on each node.
    pub loads: Vec<Load>,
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
struct Moment {
    groups: Groups,
    /// Something that passes the network on has failed.
    way_gone: bool,
    /// A machine has failed on which something could run.
    machine_gone: bool,
    /// A line works, or none is drawn.
    line: bool,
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
    fn calm_of(&self, world: World) -> &Calm {
        let at = usize::from(world.planned) * 2 + usize::from(world.worst);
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
            let upset = Upset { world: World { worst, planned, short: false }, ..Upset::default() };
            let state = self.solve_in(&upset);
            let groups = self.groups(&state, &upset);
            all.push(Calm { loads: self.loads(&upset, &state), up: state.up, groups });
        }
        self.calm = all;
        self.is_settled = true;
        self.rest = self.solve(&Upset::default());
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

    /// What is joined, over all ways that are there in this world.
    pub(super) fn groups(&self, state: &State, upset: &Upset) -> Groups {
        let mut of: Vec<u32> = (0..self.nodes.len() as u32).collect();
        for (i, lead) in self.leads.iter().enumerate().filter(|(_, l)| !l.power) {
            let counts = !upset.pulled.contains(&i) && !(upset.world.worst && self.doubtful.contains(&i));
            if counts && state.on(lead.from) && state.on(lead.to) {
                let (a, b) = (first_of(&mut of, lead.from), first_of(&mut of, lead.to));
                of[a.max(b)] = a.min(b) as u32;
            }
        }
        for at in 0..of.len() {
            of[at] = first_of(&mut of, at) as u32;
        }
        let outside = self.lines.iter().filter(|l| state.on(**l)).map(|l| of[*l]).collect();
        let mut size = vec![0; of.len()];
        for (i, node) in self.nodes.iter().enumerate().filter(|(i, _)| state.on(*i)) {
            if matches!(node.kind, Kind::Gear { .. } | Kind::Line) {
                size[of[i] as usize] += 1;
            }
        }
        Groups { of, outside, size }
    }

    fn moment(&self, state: &State, upset: &Upset) -> Moment {
        let calm = self.calm_of(upset.world);
        let (mut way_gone, mut machine_gone) = (false, false);
        for (i, node) in self.nodes.iter().enumerate() {
            if !self.is_settled || !calm.up[i] || state.up[i] {
                continue;
            }
            match node.kind {
                Kind::Line => way_gone = true,
                Kind::Gear { .. } if passes(node.sort.as_ref()) => way_gone = true,
                Kind::Gear { .. } => machine_gone = true,
                _ => {}
            }
        }
        // A line that is only planned, or out of use, says nothing of how it is reached now.
        let mut lines = self.lines.iter().filter(|l| !self.is_absent(**l, upset.world)).peekable();
        let line = !upset.no_internet && (lines.peek().is_none() || lines.any(|l| state.on(*l)));
        Moment { groups: self.groups(state, upset), way_gone, machine_gone, line }
    }

    /// Whether one place reaches another. `worst` says what to take of what nobody has drawn.
    fn joined(&self, a: Root, b: Root, upset: &Upset, now: &Moment, worst: bool) -> bool {
        let calm = &self.calm_of(upset.world).groups;
        let maybe = !worst || !now.way_gone;
        match (a, b) {
            (Root::Outside, Root::Outside) => true,
            // How they are joined themselves is written nowhere, and makes nothing doubtful. A
            // machine that has nobody left to talk to is out of their reach too.
            (Root::Somewhere, Root::Outside) | (Root::Outside, Root::Somewhere) => now.line,
            (Root::Somewhere, Root::Device(d)) | (Root::Device(d), Root::Somewhere) => {
                !self.is_settled || calm.size(d) < 2 || now.groups.size(d) > 1
            }
            (Root::Somewhere, _) | (_, Root::Somewhere) => true,
            (Root::Device(a), Root::Device(b)) => {
                now.groups.of(a) == now.groups.of(b) || !self.is_settled || calm.of(a) != calm.of(b) && maybe
            }
            (Root::Device(d), Root::Outside) | (Root::Outside, Root::Device(d)) => {
                let out = now.groups.is_out(d) && !upset.no_internet;
                out || (!self.is_settled || !calm.is_out(d)) && now.line && maybe
            }
            (Root::Unknown, Root::Outside) | (Root::Outside, Root::Unknown) => now.line && maybe,
            (Root::Unknown, _) | (_, Root::Unknown) => maybe,
        }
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
            (Root::Device(d), Root::Outside) | (Root::Outside, Root::Device(d)) => groups.is_out(d),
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
        let doubt = missed.filter(|_| doubtful).map(|goal| self.doubt_of(from, goal, state, upset));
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

    /// What nobody has written down about the way from one of these places to something.
    fn doubt_of(&self, from: &[Root], goal: Goal, state: &State, upset: &Upset) -> Doubt {
        let to: Vec<Root> = match goal {
            Goal::Device(n) => vec![Root::Device(n)],
            Goal::Service(n) if state.places[n].contains(&Root::Unknown) => return Doubt::Place(n),
            Goal::Service(n) => state.places[n].clone(),
            Goal::Outside => vec![Root::Outside],
        };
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
        let ends = to.iter().chain(from).filter_map(device);
        let alone = ends.min_by_key(|d| (calm.is_out(*d), calm.size(*d)));
        alone.map_or(Doubt::Cable(0), Doubt::Cable)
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
            if upset.world.worst && now.machine_gone {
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
    /// are those then.
    pub(crate) fn course(&self, upset: &mut Upset) -> (State, Vec<Load>) {
        loop {
            let state = self.solve_in(upset);
            let loads = self.loads(upset, &state);
            let more = self.too_much(upset, &state, &loads);
            if more.is_empty() {
                let state = if self.has_planned { self.solve(upset) } else { state };
                return (state, loads);
            }
            upset.tripped.extend(more.into_iter().map(|m| m.0));
        }
    }

    /// The same in one world.
    pub(crate) fn solve_in(&self, upset: &Upset) -> State {
        self.step_by_step(upset, false)
    }

    /// Looks only at what leans on something that has changed, or at everything after each step,
    /// which is slow and gives the same.
    pub(super) fn step_by_step(&self, upset: &Upset, everything: bool) -> State {
        let n = self.nodes.len();
        let mut state = State {
            up: vec![true; n],
            step: vec![0; n],
            because: vec![None; n],
            doubt: vec![None; n],
            places: self.first.clone(),
        };
        let mut now = self.moment(&state, upset);
        let mut look: Vec<usize> = (0..n).collect();
        // Every step takes a node or a place away, so it ends.
        for step in 1.. {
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
            let mut joins = false;
            for (node, missed) in &failing {
                state.up[*node] = false;
                state.step[*node] = step;
                (state.because[*node], state.doubt[*node]) = (missed.because, missed.doubt);
                joins |= !matches!(self.nodes[*node].kind, Kind::Service(_) | Kind::Person(_));
            }
            let changed = failing.iter().map(|f| f.0).chain(left.iter().map(|l| l.0));
            look.extend(changed.flat_map(|n| &self.leaning[n]));
            for (node, places) in left {
                state.places[node] = places;
            }
            if joins {
                now = self.moment(&state, upset);
                look.extend(&self.order);
            }
            if everything {
                look.extend(0..n);
            }
            look.sort_unstable();
            look.dedup();
        }
        state
    }

    /// What goes on, but without something that it does better with, or with none to spare
    /// of what it had two of.
    pub fn reduced(&self, upset: &Upset, state: &State) -> Vec<usize> {
        let now = self.moment(state, upset);
        let is_less = |node: &usize| {
            if self.wants[*node].is_empty() {
                return false;
            }
            let from = match self.nodes[*node].kind {
                Kind::Person(_) => self.seats(*node, state),
                _ => state.places[*node].clone(),
            };
            self.wants[*node].iter().any(|want| {
                let met = |g: &&Goal| self.is_met(&from, **g, state, upset, &now, false);
                let met = want.any.iter().filter(met).count();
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

    /// Whether more hangs on a node than before, of what nobody knows the watts.
    fn gets_more(&self, node: usize, upset: &Upset, state: &State) -> bool {
        let before = &self.calm_of(upset.world).up;
        let is_open = |i: &usize| matches!(self.nodes[*i].kind, Kind::Gear { watts: None, .. });
        (0..self.nodes.len()).filter(|i| state.up[*i] && is_open(i)).any(|i| {
            let now = self.share(i, node, &state.up, &upset.pulled);
            now > self.share(i, node, before, &HashSet::new()) + 1e-6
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
        let mut out = Vec::new();
        for (node, rated) in &self.rated {
            let (node, load) = (*node, loads[*node]);
            if !state.up[node] || load.is_none() {
                continue;
            }
            let more = load.watts > calm[node].watts + 1e-3 || on.contains(&node);
            if more && load.watts > rated + 1e-2 {
                out.push((node, false));
            } else if upset.world.worst && load.open && (more || self.gets_more(node, upset, state)) {
                out.push((node, true));
            }
        }
        out
    }

    /// Whether more is on it than it is made for, before anything fails.
    pub fn is_overloaded(&self, node: usize) -> bool {
        let rated = self.rated.iter().find(|r| r.0 == node);
        rated.is_some_and(|(_, rated)| self.calm[0].loads[node].watts > rated + 1e-2)
    }

    /// What is left where some is down, and how that is joined. Only what is in use counts.
    fn left(
        &self,
        down: &dyn Fn(usize) -> bool,
        pulled: &HashSet<usize>,
        world: World,
    ) -> (Vec<bool>, Groups) {
        let calm = self.calm_of(world);
        let up: Vec<bool> = (0..self.nodes.len()).map(|n| calm.up[n] && !down(n)).collect();
        let state = State { up, ..State::default() };
        let groups = self.groups(&state, &Upset { pulled: pulled.clone(), world, ..Upset::default() });
        (state.up, groups)
    }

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

    /// What still runs and is newly cut off. With a line to the internet in reach before, that is
    /// having none now. With none, it is having had others to talk to, and having nobody now. Only
    /// what is so either way is told, where the diagram and the racks do not agree.
    pub fn cut_off(&self, down: &dyn Fn(usize) -> bool, pulled: &HashSet<usize>) -> HashSet<usize> {
        let mut all = self.cut_off_in(World::default(), down, pulled);
        if !self.doubtful.is_empty() && !all.is_empty() {
            let other = self.cut_off_in(World { worst: true, ..World::default() }, down, pulled);
            all.retain(|n| other.contains(n));
        }
        all
    }

    fn cut_off_in(
        &self,
        world: World,
        down: &dyn Fn(usize) -> bool,
        pulled: &HashSet<usize>,
    ) -> HashSet<usize> {
        let calm = &self.calm_of(world).groups;
        let (up, now) = self.left(down, pulled, world);
        let is_cut = |n: &usize| match calm.is_out(*n) {
            true => !now.is_out(*n),
            false => calm.size(*n) > 1 && now.size(*n) < 2,
        };
        let is_gear = |n: &usize| up[*n] && matches!(self.nodes[*n].kind, Kind::Gear { .. });
        (0..self.nodes.len()).filter(is_gear).filter(is_cut).collect()
    }

    /// What is joined to the greater part of what is left, where some is down: at least half of
    /// it, and no machine on its own. Only what is in use counts.
    pub fn main_part(&self, down: &dyn Fn(usize) -> bool, pulled: &HashSet<usize>) -> HashSet<usize> {
        let calm = &self.calm[0];
        let (_, groups) = self.left(down, pulled, World::default());
        let is_gear = |n: &usize| matches!(self.nodes[*n].kind, Kind::Gear { .. } | Kind::Line);
        let left: Vec<usize> =
            (0..self.nodes.len()).filter(|n| calm.up[*n] && !down(*n) && is_gear(n)).collect();
        // What was joined before is one part, however many there are.
        let mut whole: HashMap<u32, u32> = HashMap::new();
        for n in &left {
            *whole.entry(calm.groups.of(*n)).or_default() += 1;
        }
        let is_main = |n: &usize| {
            let own = groups.size(*n);
            own > 1 && own * 2 >= whole.get(&calm.groups.of(*n)).copied().unwrap_or(0)
        };
        left.into_iter().filter(is_main).collect()
    }

    /// Whether nothing here has a way to the internet any more, where something had one.
    pub fn is_shut(&self, down: &dyn Fn(usize) -> bool) -> bool {
        let calm = &self.calm[0];
        let (up, groups) = self.left(down, &HashSet::new(), World::default());
        let is_out = |n: &usize, groups: &Groups| {
            matches!(self.nodes[*n].kind, Kind::Gear { .. }) && groups.is_out(*n)
        };
        let all = 0..self.nodes.len();
        all.clone().any(|n| calm.up[n] && is_out(&n, &calm.groups))
            && !all.into_iter().any(|n| up[n] && is_out(&n, &groups))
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
}
