//! "What stops if…?", soberly: what stops, when, what it missed, what goes on, and who
//! notices. The tale of the playful view is made of the same steps.

use std::collections::HashSet;

use crate::{
    falls::{Course, Falls},
    lasts::SOMETIME,
    net::{Doubt, Granted, Kind, Net, Root, State, Status, Upset, World},
};

/// What becomes of one thing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fate {
    GoesOn,
    /// It is off before anything happens, because nothing in its rack gives it power.
    Off,
    /// It goes on without something that it does better with, or with none to spare.
    Less,
    Stops {
        /// Minutes until then, for what a battery carries for a while. 0 is at once, and
        /// [`SOMETIME`] when it is certain to stop and nobody knows when.
        after: f32,
        /// Its place in the order in which things stop at that moment, from 1.
        step: usize,
        /// The nearest thing that it had to have.
        because: Option<usize>,
    },
    /// It may stop, or not. What it hangs on is not written down.
    NotKnown(Doubt),
}

/// How it all ends.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// By node.
    pub fates: Vec<Fate>,
    /// Batteries that were used, and how many minutes each one lasts.
    pub batteries: Vec<(usize, f32)>,
    /// What stops at a time that nobody knows does so within so many minutes.
    pub at_most: Option<f32>,
    /// What gave out because too much was on it.
    pub tripped: Vec<usize>,
    /// Services that go on in another place than usual, and where.
    pub moved: Vec<(usize, Root)>,
    /// By node, whether what goes on is cut off, and when. For people who say nothing of what they
    /// need, whether they notice by that.
    pub cut: Vec<Fate>,
    /// What is still joined to the greater part of the network at first, or may be.
    pub rest: HashSet<usize>,
    /// Services that go on at first where nobody here reaches them any more, on the internet or at a
    /// provider: see [`Net::away`].
    pub away: Vec<usize>,
    /// Into which parts the network falls that cannot reach each other, by node.
    pub falls: Falls,
    /// How the parts come about in each world.
    courses: Vec<Course>,
    /// Devices that Health counts as lost at once and for certain where no line is in reach.
    pub strays: Vec<usize>,
    /// They have lost the way out, and not the greater part of the network.
    pub is_way_out: bool,
    /// What was asked about.
    pub asked: HashSet<usize>,
    /// What the answer takes for granted.
    pub granted: Granted,
}

/// How it goes in one world.
struct Run {
    /// When each node stops. `None` for what did not work before.
    ends: Vec<Option<f32>>,
    step: Vec<usize>,
    because: Vec<Option<usize>>,
    doubt: Vec<Option<Doubt>>,
    batteries: Vec<(usize, f32)>,
    /// For each battery of which nobody knows how long it lasts, how long it does at most.
    bounds: Vec<Option<f32>>,
    tripped: Vec<(usize, bool)>,
    moved: Vec<(usize, Root)>,
    less: Vec<usize>,
    /// When each node is cut off, or never.
    cut: Vec<f32>,
    rest: HashSet<usize>,
    away: Vec<usize>,
    course: Course,
    strays: (HashSet<usize>, bool),
    granted: Granted,
}

fn run(net: &Net, upset: &Upset) -> Run {
    let count = net.nodes.len();
    let before = net.before_it(upset.world);
    let mut upset = upset.clone();
    let mut out = Run {
        ends: before.iter().map(|up| up.then_some(f32::INFINITY)).collect(),
        step: vec![0; count],
        because: vec![None; count],
        doubt: vec![None; count],
        batteries: Vec::new(),
        bounds: Vec::new(),
        tripped: Vec::new(),
        moved: Vec::new(),
        less: Vec::new(),
        cut: vec![f32::INFINITY; count],
        rest: HashSet::new(),
        away: Vec::new(),
        course: Course { world: upset.world, moments: Vec::new() },
        strays: (HashSet::new(), false),
        granted: Granted::default(),
    };
    let held = |n: usize| if let Kind::Ups { watt_hours } = net.nodes[n].kind { watt_hours } else { None };
    let mut left: Vec<f32> = (0..count).map(|n| held(n).unwrap_or(0.)).collect();
    let mut guessed: HashSet<usize> = HashSet::new();
    let mut now = 0.;
    // Each round empties a battery, so there are at most as many as those.
    for round in 0..=count {
        let (state, moment, loads) = loop {
            let (state, moment) = net.solve_with(&upset);
            if net.is_fed_as_before(&upset, &state) {
                break (state, moment, Vec::new());
            }
            let loads = net.loads(&upset, &state);
            // What cannot carry what it gets now gives out, all of those at once, and again.
            let more = net.too_much(&upset, &state, &loads);
            if more.is_empty() {
                break (state, moment, loads);
            }
            upset.tripped.extend(more.iter().map(|m| m.0));
            out.tripped.extend(more);
        };
        out.note(net, &state, now);
        let reach = net.reach(&state, &moment, &upset);
        for node in reach.cut_off() {
            out.cut[node] = out.cut[node].min(now);
        }
        if round == 0 {
            // Only of what is cut off is it asked what it still has.
            if out.cut.iter().any(|c| c.is_finite()) {
                out.rest = reach.main_part();
            }
            out.strays = reach.strays();
            // One cloud that hangs on another is no matter of ours while there is internet here.
            if reach.is_shut() {
                out.away = net.away(&state, &moment, &upset);
            }
        }
        out.granted.extend(reach.granted());
        let fallen = reach.fallen();
        if !fallen.is_empty() {
            out.course.moments.push((round, now, fallen));
        }
        let used: Vec<usize> =
            net.on_battery(&upset, &state).into_iter().filter(|ups| !loads[*ups].is_none()).collect();
        let lasts = |ups: usize| match held(ups) {
            Some(_) if !loads[ups].open => left[ups] / loads[ups].watts * 60.,
            held if upset.world.short[if held.is_some() { 1 } else { 2 * usize::from(loads[ups].open) }] => {
                0.
            }
            _ => (SOMETIME - now).max(0.),
        };
        for ups in used.iter().filter(|u| held(**u).is_none() || loads[**u].open) {
            if guessed.insert(*ups) {
                let load = loads[*ups].watts;
                out.bounds.push(held(*ups).filter(|_| load > 0.).map(|_| now + left[*ups] / load * 60.));
            }
        }
        let times: Vec<f32> = used.iter().map(|ups| lasts(*ups)).collect();
        let Some(next) = times.iter().copied().reduce(f32::min) else {
            out.less = net.reduced(&upset, &state, &moment);
            break;
        };
        now += next;
        for (ups, time) in used.into_iter().zip(times) {
            left[ups] = (left[ups] - loads[ups].watts * next / 60.).max(0.);
            // Those that run out within a few seconds of each other do so together.
            if time - next < 0.1 {
                upset.empty.insert(ups);
                out.batteries.push((ups, now));
            }
        }
    }
    out
}

impl Run {
    fn note(&mut self, net: &Net, state: &State, now: f32) {
        for (i, end) in self.ends.iter_mut().enumerate() {
            if !state.up[i] && *end == Some(f32::INFINITY) {
                *end = Some(now);
                (self.step[i], self.because[i], self.doubt[i]) =
                    (state.step[i], state.because[i], state.doubt[i]);
            }
        }
        for service in &net.services {
            let (node, at) = (service.node, state.places[service.node].first());
            if let Some(at) = at.filter(|at| state.up[node] && net.usual_place(node) != Some(**at)) {
                self.moved.retain(|m| m.0 != node);
                self.moved.push((node, *at));
            }
        }
    }

    /// What nobody has written down and this hangs on.
    fn doubt(&self, node: usize) -> Option<Doubt> {
        let mut at = node;
        for _ in 0..self.ends.len() {
            if let Some(doubt) = self.doubt[at] {
                return Some(doubt);
            }
            if self.tripped.contains(&(at, true)) {
                return Some(Doubt::Load(at));
            }
            at = self.because[at]?;
        }
        None
    }

    /// Of what had several sources only one is named as the cause, and that can be the one that
    /// was asked about. Another of them may have given out under a load that nobody knows.
    fn gave_way(&self, net: &Net, node: usize) -> Option<Doubt> {
        let gave: Vec<usize> = self.tripped.iter().filter(|t| t.1).map(|t| t.0).collect();
        let mut next = vec![node];
        let mut seen: HashSet<usize> = HashSet::from([node]);
        while let Some(at) = next.pop().filter(|_| !gave.is_empty()) {
            if gave.contains(&at) {
                return Some(Doubt::Load(at));
            }
            // What it runs on, or what gives it power.
            let lost = self.because[at];
            let into = net.leads.iter().filter(|l| l.power && l.to == at).map(|l| l.from);
            next.extend(into.chain(lost).filter(|n| seen.insert(*n)));
        }
        None
    }

    /// Whether a battery is used at all can hang on what gave out behind it, or on the other source
    /// of what it carries.
    fn gave_behind(&self, net: &Net, node: usize) -> Option<Doubt> {
        let mut next = vec![node];
        let mut seen: HashSet<usize> = HashSet::from([node]);
        while let Some(at) = next.pop() {
            if let Some(doubt) = self.doubt(at).or_else(|| self.gave_way(net, at)) {
                return Some(doubt);
            }
            let onto = net.leads.iter().filter(|l| l.power && l.from == at).map(|l| l.to);
            next.extend(onto.filter(|n| seen.insert(*n)));
        }
        None
    }
}

/// Lets trouble run its course, also after the batteries are empty. What is not written down is
/// tried both ways, and where that gives two answers it is not known.
pub fn what_if(net: &Net, upset: &Upset) -> Outcome {
    let runs = |planned: bool| -> Vec<Run> {
        let mut out = Vec::new();
        for worst in [false, true] {
            if worst && !net.is_open {
                break;
            }
            let world = World::new(worst, false, planned);
            let long = run(net, &Upset { world, ..upset.clone() });
            // Only where there is a battery of which nobody knows the time.
            let is_guess = !long.bounds.is_empty();
            out.push(long);
            if is_guess {
                out.push(run(net, &Upset { world: World::new(worst, true, planned), ..upset.clone() }));
            }
        }
        out
    };
    let mut in_use = runs(false);
    let planned = if net.status.contains(&Status::Planned) { runs(true) } else { Vec::new() };
    let less = [&in_use, &planned].map(|all| -> HashSet<usize> {
        all.first().map_or_else(HashSet::new, |run| run.less.iter().copied().collect())
    });
    let mut fates: Vec<Fate> = Vec::with_capacity(net.nodes.len());
    for node in 0..net.nodes.len() {
        let is_planned = net.status[node] == Status::Planned;
        let (all, less) = if is_planned { (&planned, &less[1]) } else { (&in_use, &less[0]) };
        // Whether it worked before is not known either, and that is said of the design as it is.
        if all.iter().any(|run| run.ends[node].is_none()) {
            fates.push(Fate::Off);
            continue;
        }
        let end = |run: &Run| run.ends[node].unwrap_or(f32::INFINITY);
        let usual = &all[0];
        let first = end(usual);
        fates.push(if all.iter().all(|run| !end(run).is_finite()) {
            if less.contains(&node) { Fate::Less } else { Fate::GoesOn }
        } else if all.iter().any(|run| !end(run).is_finite()) {
            let worst = || all.iter().filter(|run| end(run).is_finite());
            let doubt = worst().find_map(|run| run.doubt(node));
            let doubt = doubt.or_else(|| worst().find_map(|run| run.gave_way(net, node)));
            let doubt = doubt.or_else(|| all.iter().find_map(|run| run.gave_behind(net, node)));
            Fate::NotKnown(doubt.unwrap_or(Doubt::Other(node)))
        } else {
            let same = all.iter().all(|run| (end(run) - first).abs() < 1e-3);
            Fate::Stops {
                after: if same { first } else { SOMETIME },
                step: usual.step[node],
                because: usual.because[node],
            }
        });
    }
    // What is only planned is never told as newly cut off.
    let cut = |node: usize| {
        let is_person = matches!(net.nodes[node].kind, Kind::Person(_));
        // Whoever cannot go on notices that too, if it comes first.
        let end = |run: &Run| run.ends[node].filter(|_| is_person).unwrap_or(f32::INFINITY);
        let at = |run: &Run| run.cut[node].min(end(run));
        let first = at(&in_use[0]);
        let is_never = |run: &Run| !at(run).is_finite();
        if in_use.iter().all(|run| !run.cut[node].is_finite()) {
            Fate::GoesOn
        } else if in_use.iter().any(is_never) {
            // Something may give out under a load that nobody knows, or a link may be none.
            let gave = in_use.iter().flat_map(|r| &r.tripped).find(|t| t.1);
            Fate::NotKnown(gave.map_or_else(|| net.doubt_of_cut(node), |t| Doubt::Load(t.0)))
        } else {
            let same = in_use.iter().all(|r| (at(r) - first).abs() < 1e-3);
            Fate::Stops { after: if same { first } else { SOMETIME }, step: 1, because: None }
        }
    };
    let cut = (0..net.nodes.len()).map(cut).collect();
    let rest = in_use.iter().flat_map(|run| run.rest.iter().copied()).collect();
    let mut granted = Granted::default();
    in_use.iter_mut().for_each(|run| granted.extend(std::mem::take(&mut run.granted)));
    let courses: Vec<Course> = in_use.iter_mut().map(|run| std::mem::take(&mut run.course)).collect();
    let is_stray = |n: &usize| in_use.iter().all(|run| run.strays.0.contains(n));
    let mut strays: Vec<usize> = in_use[0].strays.0.iter().copied().filter(is_stray).collect();
    strays.sort_unstable();
    let is_away = |n: &usize| in_use.iter().all(|run| run.away.contains(n));
    let away = in_use[0].away.iter().copied().filter(is_away).collect();
    let usual = in_use.swap_remove(0);
    let bounds: Option<Vec<f32>> = usual.bounds.iter().copied().collect();
    Outcome {
        fates,
        at_most: bounds.and_then(|all| all.into_iter().reduce(f32::max)),
        batteries: usual.batteries,
        tripped: usual.tripped.into_iter().map(|t| t.0).collect(),
        moved: usual.moved,
        cut,
        rest,
        away,
        falls: Falls::new(&courses, &mut |world| run(net, &Upset { world, ..upset.clone() }).course),
        courses,
        strays,
        is_way_out: usual.strays.1,
        asked: upset.broken.clone(),
        granted,
    }
}

impl Outcome {
    /// The parts it is in at once, without a word on what comes later.
    pub(crate) fn falls_now(&self, net: &Net, upset: &Upset) -> Falls {
        let now = |mut course: Course| {
            course.moments.retain(|m| m.0 == 0);
            course
        };
        let all: Vec<Course> = self.courses.iter().cloned().map(now).collect();
        Falls::new(&all, &mut |world| now(run(net, &Upset { world, ..upset.clone() }).course))
    }

    pub fn stops(&self, node: usize) -> bool {
        matches!(self.fates.get(node), Some(Fate::Stops { .. }))
    }

    /// What stops, in its order, without what was asked about.
    pub fn stopped(&self) -> Vec<usize> {
        let when = |node: usize| match self.fates[node] {
            Fate::Stops { after, step, .. } => (after, step),
            _ => (f32::MAX, 0),
        };
        let mut all: Vec<usize> =
            (0..self.fates.len()).filter(|n| self.stops(*n) && !self.asked.contains(n)).collect();
        all.sort_by(|a, b| {
            let (a, b) = (when(*a), when(*b));
            a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))
        });
        all
    }

    /// How many people cannot go on.
    pub fn people(&self, net: &Net) -> u64 {
        net.people.iter().filter(|p| self.stops(p.node)).map(|p| u64::from(p.size)).sum()
    }

    /// The way from something that stopped back to where it began, the nearest first.
    pub fn why(&self, node: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut at = node;
        while let Some(Fate::Stops { because: Some(cause), .. }) = self.fates.get(at)
            && !out.contains(cause)
            && *cause != node
        {
            out.push(*cause);
            at = *cause;
        }
        out
    }

    /// "2 devices and 5 services stop at once, and 1 device after 44 minutes. 3 people cannot
    /// go on."
    pub fn words(&self, net: &Net) -> String {
        let plural = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
        let mut moments: Vec<(f32, usize, usize)> = Vec::new();
        for node in self.stopped() {
            let Fate::Stops { after, .. } = self.fates[node] else { continue };
            if !matches!(moments.last(), Some((at, ..)) if *at == after) {
                moments.push((after, 0, 0));
            }
            if let Some((_, gear, services)) = moments.last_mut() {
                match net.nodes[node].kind {
                    Kind::Service(_) => *services += usize::from(net.counts_as_service(node)),
                    Kind::Gear { .. } => *gear += 1,
                    _ => {}
                }
            }
        }
        moments.retain(|(_, gear, services)| gear + services > 0);
        let mut parts = Vec::new();
        for (i, (after, gear, services)) in moments.iter().enumerate() {
            let mut what = Vec::new();
            if *gear > 0 {
                what.push(plural(*gear, "device"));
            }
            if *services > 0 {
                what.push(plural(*services, "service"));
            }
            let verb = match i {
                0 if gear + services == 1 => " stops",
                0 => " stop",
                _ => "",
            };
            let when = if *after == 0. {
                "at once".to_owned()
            } else if *after >= SOMETIME {
                crate::lasts::after(*after)
            } else if *after < 1.5 {
                "after a minute".to_owned()
            } else {
                format!("after {} minutes", crate::lasts::whole(*after))
            };
            parts.push(format!("{}{verb} {when}", what.join(" and ")));
        }
        const SHOWN: usize = 3;
        let more = parts.len().saturating_sub(SHOWN);
        parts.truncate(SHOWN);
        if more > 0 {
            parts.push("more later".into());
        }
        let last = parts.pop();
        let mut text = match (parts.is_empty(), last) {
            (_, None) => "Nothing else stops.".to_owned(),
            (true, Some(last)) => format!("{last}."),
            (false, Some(last)) => format!("{}, and {last}.", parts.join(", ")),
        };
        match self.people(net) {
            0 => {}
            1 => text += " 1 person cannot go on.",
            n => text += &format!(" {n} people cannot go on."),
        }
        text
    }
}
