//! The course of a mishap in time, and what is said about it.

use nexmap_model::DeviceType;

use crate::{
    falls::Falls,
    lasts::Lasts,
    net::{Kind, Net, NoPower, Node, State, Status, Upset, card_terminal},
    what_if::{Fate, what_if},
};

/// Seconds between two steps of something going out, and between two things of one step.
const STEP: f32 = 0.55;
const APART: f32 = 0.1;
/// How long one thing takes to go out or come on.
pub const FADE: f32 = 0.4;
/// Time for whoever does it to arrive, before anything stops.
pub const ARRIVES: f32 = 1.3;
/// Seconds that a minute on the battery takes to watch.
pub const MINUTE: f32 = 0.45;

/// Who or what did it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mishap {
    /// On a power strip that it can get at.
    Cat(usize),
    /// Who needs the socket that this is in.
    Cleaner(usize),
    Digger,
    Outage,
    Pulled(usize),
    /// A mug that fell over next to a machine.
    Coffee(usize),
    /// Lightning in the street: neither power nor a line.
    Storm,
}

/// What has happened so far, as levels from 0, out, to 1, working.
#[derive(Clone, Debug)]
pub struct Tale {
    pub mishap: Option<Mishap>,
    pub upset: Upset,
    pub state: State,
    /// When each node changes, and from what level. Seconds from the start.
    turns: Vec<Turn>,
    /// Batteries in use: which, how many minutes they hold, and when they started. One of which
    /// nobody knows that holds without end here.
    pub batteries: Vec<(usize, f32, f32)>,
    /// Batteries that are empty sooner than that, as more is on them than is written down.
    at_most: Vec<usize>,
    /// By battery that has been in use, the part of it that is left.
    charge: Vec<(usize, f32)>,
    /// What goes on only as far as is written down: it may have stopped as well.
    pub open: Vec<usize>,
    /// What goes on, and is cut off or not: that is not written down.
    pub perhaps: Vec<usize>,
    /// It goes on from an earlier part, so whoever did it has been there for a while.
    pub again: bool,
    /// Everything has come back, and this is that.
    pub waking: bool,
    /// What it began with, while everything comes back. It is told apart from what went with it.
    pub mended: Vec<usize>,
    /// Devices that run on and are cut off.
    pub cut: Vec<usize>,
    /// Devices that have only lost the internet, and still reach the rest.
    pub offline: Vec<usize>,
    /// People who notice only by what is cut off.
    pub cut_people: Vec<usize>,
    /// Into which parts the network has fallen.
    pub falls: Falls,
    /// What all of that takes for granted, a sentence each.
    pub granted: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Turn {
    at: f32,
    from: f32,
    to: f32,
}

impl Turn {
    fn still(level: f32) -> Self {
        Self { at: 0., from: level, to: level }
    }
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Tale {
    pub fn calm(net: &Net) -> Self {
        Self {
            mishap: None,
            upset: Upset::default(),
            state: net.rest.clone(),
            turns: net.rest.up.iter().map(|up| Turn::still(f32::from(u8::from(*up)))).collect(),
            batteries: Vec::new(),
            at_most: Vec::new(),
            charge: Vec::new(),
            open: Vec::new(),
            perhaps: Vec::new(),
            again: false,
            waking: false,
            mended: Vec::new(),
            cut: Vec::new(),
            offline: Vec::new(),
            cut_people: Vec::new(),
            falls: Falls::default(),
            granted: Vec::new(),
        }
    }

    /// Whether somebody goes on as if nothing had happened.
    pub fn goes_on(&self, person: usize, clock: f32) -> bool {
        self.level(person, clock) > 0.5 && (clock < ARRIVES || !self.cut_people.contains(&person))
    }

    /// Something happens now. The clock starts again at zero. A cable that was pulled before stays
    /// out when the next one is pulled.
    pub fn happen(net: &Net, mishap: Mishap, clock: f32, before: &Self) -> Self {
        let mut upset = Upset::default();
        match mishap {
            Mishap::Cat(node) | Mishap::Cleaner(node) | Mishap::Coffee(node) => {
                upset.broken.insert(node);
            }
            Mishap::Digger => upset.broken.extend(net.nodes.iter().position(|n| n.kind == Kind::Line)),
            Mishap::Outage => {
                upset.broken.insert(0);
            }
            Mishap::Pulled(lead) => {
                if let Some(Mishap::Pulled(_)) = before.mishap {
                    upset = before.upset.clone();
                }
                upset.pulled.insert(lead);
            }
            Mishap::Storm => {
                upset.broken.insert(0);
                upset.broken.extend(net.nodes.iter().position(|n| n.kind == Kind::Line));
            }
        }
        let wait = if matches!(mishap, Mishap::Pulled(_) | Mishap::Outage) { 0.35 } else { ARRIVES };
        // It goes on from there only when more is pulled. Otherwise all batteries are full again.
        let charge = if upset.pulled.len() > 1 { before.charge_at(clock) } else { Vec::new() };
        Self::from(net, Some(mishap), upset, before, charge, clock, wait)
    }

    /// Plugs some cables in again while others stay out. `None` where none does, which is
    /// [`Self::mend`].
    pub fn plug_in(&self, net: &Net, leads: &[usize], clock: f32) -> Option<Self> {
        let mut upset = self.upset.clone();
        upset.pulled.retain(|l| !leads.contains(l));
        let last = upset.pulled.iter().copied().max()?;
        Some(Self::from(net, Some(Mishap::Pulled(last)), upset, self, self.charge_at(clock), clock, 0.1))
    }

    /// What is left in each battery that has been in use, as a part of the whole.
    fn charge_at(&self, clock: f32) -> Vec<(usize, f32)> {
        let mut out = self.charge.clone();
        for (ups, whole, _) in self.batteries.iter().filter(|b| b.1.is_finite()) {
            let left = self.left(*ups, clock).unwrap_or(0.) / whole.max(f32::EPSILON);
            match out.iter_mut().find(|c| c.0 == *ups) {
                Some(own) => own.1 *= left,
                None => out.push((*ups, left)),
            }
        }
        out
    }

    fn from(
        net: &Net,
        mishap: Option<Mishap>,
        mut upset: Upset,
        before: &Self,
        charge: Vec<(usize, f32)>,
        clock: f32,
        wait: f32,
    ) -> Self {
        // Who stops, is cut off or notices is worked out where the Plan has it from. Here is only when
        // each of them is seen to.
        let outcome = what_if(net, &upset);
        let falls = outcome.falls_now(net, &upset);
        let (mut state, loads, batteries_in_use) = net.course(&mut upset);
        for (i, fate) in outcome.fates.iter().enumerate() {
            match fate {
                Fate::Stops { after, step, because } if *after <= 0. => {
                    (state.up[i], state.step[i], state.because[i]) = (false, *step, *because);
                }
                // What was off before stays so, and what may stop goes on, and is told of.
                Fate::Off => {}
                _ => state.up[i] = net.rest.up[i],
            }
            // Nothing stops of what is only planned, unless something happens to that itself.
            if net.status[i] == Status::Planned && !upset.broken.contains(&i) {
                state.up[i] = net.rest.up[i];
            }
        }
        let mut turns: Vec<Turn> = Vec::with_capacity(net.nodes.len());
        let mut seen = vec![0usize; net.nodes.len() + 2];
        for i in 0..net.nodes.len() {
            let from = before.level(i, clock);
            let to = f32::from(u8::from(state.up[i]));
            let step = state.step[i];
            let place = seen.get_mut(step).map_or(0, |s| std::mem::replace(s, *s + 1));
            let at = wait + step.saturating_sub(1) as f32 * STEP + place as f32 * APART;
            turns.push(Turn { at, from, to });
        }
        let (mut batteries, mut at_most) = (Vec::new(), Vec::new());
        for ups in batteries_in_use {
            let left = charge.iter().find(|c| c.0 == ups).map_or(1., |c| c.1);
            match net.minutes_of(ups, loads[ups]) {
                Some(Lasts::For(minutes)) => batteries.push((ups, minutes * left, wait)),
                Some(Lasts::AtMost(minutes)) => {
                    batteries.push((ups, minutes * left, wait));
                    at_most.push(ups);
                }
                Some(Lasts::Unknown { .. }) => batteries.push((ups, f32::INFINITY, wait)),
                None => {}
            }
        }
        let is_there = |i: &usize| state.up[*i] && net.rest.up[*i];
        let every = || (0..net.nodes.len()).filter(is_there);
        let is_person = |i: &usize| matches!(net.nodes[*i].kind, Kind::Person(_));
        // Whether something goes on that is only planned is no question yet.
        let in_use = |i: &usize| net.status[*i] != Status::Planned;
        let open: Vec<usize> =
            every().filter(in_use).filter(|i| matches!(outcome.fates[*i], Fate::NotKnown(_))).collect();
        // As in the Plan, a way out that is left alone is not cut off.
        let is_way_out = |i: &usize| net.is_way_out(*i);
        let is_unsure =
            |i: &usize| matches!(outcome.cut[*i], Fate::NotKnown(_)) && !open.contains(i) && !is_way_out(i);
        let perhaps = every().filter(in_use).filter(is_unsure).collect();
        let is_lost = |i: &usize| matches!(outcome.cut[*i], Fate::Stops { after, .. } if after <= 0.);
        let (cut_people, lost): (Vec<usize>, Vec<usize>) = every().filter(is_lost).partition(is_person);
        let lost = lost.into_iter().filter(|i| !is_way_out(i));
        let (offline, cut) = lost.partition(|i| outcome.rest.contains(i));
        Self {
            falls,
            mishap,
            upset,
            state,
            turns,
            batteries,
            at_most,
            charge,
            open,
            perhaps,
            again: false,
            waking: false,
            mended: Vec::new(),
            cut,
            offline,
            cut_people,
            granted: outcome.granted.words(net),
        }
    }

    /// Puts everything back, and lets it wake in the order that works.
    pub fn mend(&self, net: &Net, clock: f32) -> Self {
        let mut calm = Self::calm(net);
        let depth = net.depth();
        let mut order: Vec<(usize, usize)> = (0..net.nodes.len())
            .filter(|i| !self.state.up[*i] && net.rest.up[*i])
            .map(|i| (depth[i], i))
            .collect();
        order.sort_unstable();
        let mut at = 0.35;
        let mut last = order.first().map_or(0, |o| o.0);
        for (deep, node) in order {
            at += if deep == last { APART * 1.4 } else { STEP };
            last = deep;
            calm.turns[node] = Turn { at, from: self.level(node, clock), to: 1. };
        }
        calm.waking = true;
        calm.mended = self.upset.broken.iter().copied().collect();
        calm.mended.sort_unstable();
        calm
    }

    /// Goes on when a battery has run out by now. Nothing when none has.
    pub fn runs_out(&self, net: &Net, clock: f32) -> Option<Self> {
        let gone: Vec<usize> =
            self.batteries.iter().filter(|b| self.left(b.0, clock) == Some(0.)).map(|b| b.0).collect();
        if gone.is_empty() {
            return None;
        }
        let mut upset = self.upset.clone();
        upset.empty.extend(gone);
        let charge = self.charge_at(clock);
        Some(Self { again: true, ..Self::from(net, self.mishap, upset, self, charge, clock, 0.1) })
    }

    /// Minutes left on a battery that is in use.
    pub fn left(&self, ups: usize, clock: f32) -> Option<f32> {
        let (_, whole, from) = self.batteries.iter().find(|b| b.0 == ups)?;
        Some((whole - (clock - from).max(0.) / MINUTE).max(0.))
    }

    /// How far a node works at a time: 1 in full, 0 not at all.
    pub fn level(&self, node: usize, clock: f32) -> f32 {
        let Some(turn) = self.turns.get(node) else { return 1. };
        turn.from + (turn.to - turn.from) * ease((clock - turn.at) / FADE)
    }

    /// When a node changes, and whether it comes on.
    pub fn turn(&self, node: usize) -> Option<(f32, bool)> {
        let turn = self.turns.get(node)?;
        ((turn.from - turn.to).abs() > 0.01).then_some((turn.at, turn.to > turn.from))
    }

    /// When the last thing has settled.
    pub fn end(&self) -> f32 {
        let last = self
            .turns
            .iter()
            .filter(|t| (t.from - t.to).abs() > 0.01)
            .map(|t| t.at + FADE)
            .fold(0., f32::max);
        if self.mishap.is_some() { last.max(ARRIVES + 0.4) } else { last }
    }

    /// The nodes that have stopped by a time, without what caused it and what was off before.
    pub fn stopped<'n>(&self, net: &'n Net, clock: f32) -> Vec<(usize, &'n Node)> {
        let down = |i: usize| self.level(i, clock) < 0.5 && !self.upset.broken.contains(&i) && net.rest.up[i];
        net.nodes.iter().enumerate().filter(|(i, _)| down(*i)).collect()
    }
}

fn list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn count(n: usize) -> String {
    const WORDS: [&str; 13] = [
        "no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven",
        "twelve",
    ];
    WORDS.get(n).map_or_else(|| n.to_string(), |w| (*w).to_owned())
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// What happened, and what came of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Words {
    pub what: String,
    pub then: String,
}

/// Puts a tale into words, as far as it has come.
pub fn words(net: &Net, tale: &Tale, clock: f32) -> Words {
    let lower = |i: usize| net.nodes.get(i).map_or_else(String::new, |n| named(&n.name));
    let in_use = |i: &usize| net.status[*i] != Status::Planned;
    let dark: Vec<usize> = net.dark.iter().copied().filter(in_use).collect();
    let Some(mishap) = tale.mishap else {
        return if tale.waking {
            Words { what: "Everything wakes up again.".into(), then: woken(net, tale) }
        } else if !dark.is_empty() {
            // The racks say so too, and nobody is to be told here that all is well.
            let name = |i: &usize| net.nodes.get(*i).map_or("", |n| n.name.as_str());
            let (who, them) = match dark.as_slice() {
                [one] => (format!("{} has", name(one)), "it"),
                more => (format!("{} devices have", more.len()), "them"),
            };
            let off = |want: &dyn Fn(usize, &Node) -> bool| {
                let all = net.nodes.iter().enumerate();
                let all = all.filter(|(i, _)| !net.rest.up[*i] && !dark.contains(i) && in_use(i));
                all.filter(|(i, n)| want(*i, n)).count()
            };
            let services = off(&|i, _| net.counts_as_service(i));
            // What would give it power may be there, and only not in use.
            let is_absent = |n: &usize| matches!(net.no_power.get(n), Some(NoPower::Absent(_)));
            let has_no_poe = |n: &usize| matches!(net.no_power.get(n), Some(NoPower::NoPoe(_)));
            let mut then = if dark.iter().all(has_no_poe) {
                format!("The switch gives {them} none over the cable.")
            } else if dark.iter().any(has_no_poe) {
                format!("No outlet and no switch gives {them} any.")
            } else if dark.iter().any(is_absent) {
                format!("Nothing that is in use in the rack gives {them} any.")
            } else {
                format!("No outlet is left for {them} in the rack.")
            };
            match off(&|_, n| matches!(n.kind, Kind::Gear { .. } | Kind::Ups { .. } | Kind::Strip)) {
                0 => {}
                1 => then += &format!(" One more device that hangs on {them} is off too."),
                n => {
                    then += &format!(" {} more devices that hang on {them} are off too.", capital(&count(n)))
                }
            }
            match services {
                0 => {}
                1 => then += " One service does not run because of that.",
                n => then += &format!(" {} services do not run because of that.", capital(&count(n))),
            }
            Words { what: format!("{who} no power yet."), then: format!("{then} Everything else has power.") }
        } else {
            Words {
                what: "Everything works.".into(),
                then: "Nobody thinks about it, and that is the idea.".into(),
            }
        };
    };
    let what = match mishap {
        Mishap::Cat(_) => "The cat has chosen the power strip.".into(),
        Mishap::Cleaner(_) => "The cleaner needed a socket.".into(),
        Mishap::Digger => "A digger found the fibre before the map did.".into(),
        Mishap::Outage => "The power is out in the whole street.".into(),
        Mishap::Pulled(_) if tale.upset.pulled.len() > 1 => out_words(net, tale),
        Mishap::Pulled(lead) => match net.leads.get(lead) {
            Some(l) if l.power => format!("The plug of {} is out.", lower(l.to)),
            Some(l) => format!("The cable from {} to {} is out.", lower(l.from), lower(l.to)),
            None => "A cable is out.".into(),
        },
        Mishap::Coffee(node) => format!("Coffee, for {}.", lower(node)),
        Mishap::Storm => "Lightning struck at the end of the street.".into(),
    };
    let stopped = tale.stopped(net, clock);
    let of = |ups: bool| -> Vec<String> {
        let is = |n: &Node| {
            if ups { matches!(n.kind, Kind::Ups { .. }) } else { matches!(n.kind, Kind::Gear { .. }) }
        };
        stopped.iter().filter(|(_, n)| is(n)).map(|(i, _)| lower(*i)).collect()
    };
    // What gives power is no device that anybody counts, and is named where it is all there is.
    let gear = Some(of(false)).filter(|all| !all.is_empty()).unwrap_or_else(|| of(true));
    let services = stopped.iter().filter(|(i, _)| net.counts_as_service(*i)).count();
    let people = stopped.iter().filter(|(_, n)| matches!(n.kind, Kind::Person(_))).count();
    let mut then = Vec::new();
    for ups in &tale.upset.tripped {
        then.push(format!(
            "{} gives out, because more hangs on it than it can carry.",
            capital(&lower(*ups))
        ));
    }
    for (ups, _, _) in &tale.batteries {
        let minutes = tale.left(*ups, clock).unwrap_or(0.);
        let name = capital(&lower(*ups));
        then.push(if minutes.is_infinite() {
            format!("{name} holds for a while. How long is not written down.")
        } else {
            let most = if tale.at_most.contains(ups) { "at most " } else { "" };
            // Of a battery that is all but empty at the start, there is no whole minute to say.
            match crate::lasts::whole(minutes) {
                _ if minutes < 1. => format!("{name} holds for less than a minute."),
                1 => format!("{name} holds for {most}one more minute."),
                n => format!("{name} holds for {most}{n} more minutes."),
            }
        });
    }
    let with = |n: usize| format!("{} {}", count(n), if n == 1 { "service" } else { "services" });
    // Where nobody is written down, the things say who would notice.
    let offline = cut_words(net, tale).filter(|_| clock >= ARRIVES);
    let falls = tale.falls.words().filter(|_| clock >= ARRIVES);
    let hosts: Vec<String> = stopped
        .iter()
        .filter(|(i, n)| matches!(n.kind, Kind::Service(_)) && !net.counts_as_service(*i))
        .map(|(i, _)| lower(*i))
        .collect();
    let was_off = matches!(mishap, Mishap::Pulled(lead)
        if net.leads.get(lead).is_some_and(|l| l.power && !net.rest.up[l.to]));
    match (gear.len(), services) {
        (0, 0) if was_off => then.push("It had no power before that either.".into()),
        (0, 0) if (1..=3).contains(&hosts.len()) => then.push(format!(
            "{} {}.",
            capital(&list(&hosts)),
            if hosts.len() == 1 { "stops" } else { "stop" }
        )),
        // The worst that is true is said, and somebody who is cut off has lost something.
        (0, 0) if offline.is_some() || falls.is_some() => {}
        (0, 0) if other_supplies(net, tale) > 0 && is_strip(net, tale) => {
            then.push("It goes on from its other input.".into())
        }
        (0, 0) if people == 0 && other_supplies(net, tale) > 0 => {
            then.push(match other_supplies(net, tale) {
                1 => "It has a second power supply, and goes on.".into(),
                n => format!("It has {} more power supplies, and goes on.", count(n)),
            })
        }
        (0, 0) if people == 0 && tale.batteries.is_empty() => then.push("Nothing has stopped yet.".into()),
        (0, 0) if people > 0 && mishap == Mishap::Digger => then.push("Everything inside goes on.".into()),
        (0, 0) if people > 0 => then.push("Nothing else stops.".into()),
        (0, 0) => {}
        (0, n) => then.push(format!("{} {}.", capital(&with(n)), if n == 1 { "stops" } else { "stop" })),
        (n, 0) if n <= 3 => {
            then.push(format!("{} {} dark.", capital(&list(&gear)), if n == 1 { "goes" } else { "go" }))
        }
        (n, 0) => then.push(format!("{} devices go dark.", capital(&count(n)))),
        (n, s) if n <= 2 => then.push(format!(
            "{} {} dark, and {} with {}.",
            capital(&list(&gear)),
            if n == 1 { "goes" } else { "go" },
            with(s),
            if n == 1 { "it" } else { "them" }
        )),
        (n, s) => then.push(format!("{} devices go dark, and {} with them.", capital(&count(n)), with(s))),
    }
    then.extend(offline);
    then.extend(falls);
    if clock >= ARRIVES {
        then.extend(open_words(net, tale));
    }
    then.extend(tale.granted.iter().cloned());
    Words { what, then: then.join(" ") }
}

/// What may have stopped as well, for all that is written down.
fn open_words(net: &Net, tale: &Tale) -> Option<String> {
    let open = |all: Vec<usize>, sort: &str, (one, many): (&str, &str), is_more: bool| {
        let names: Vec<String> = all.iter().map(|i| named(&net.nodes[*i].name)).collect();
        match names.as_slice() {
            [] => None,
            [own] => {
                Some(format!("Whether {own} {one} is not known: something about it is not written down."))
            }
            [a, b] => Some(format!(
                "Whether {a} and {b} {many} is not known: something about them is not written down."
            )),
            more => Some(format!(
                "Whether {}{} {sort} {many} is not known: something about them is not written down.",
                count(more.len()),
                if is_more { " more" } else { "" }
            )),
        }
    };
    let services = tale.open.iter().copied().filter(|i| net.counts_as_service(*i)).collect();
    // "More" than those that were told of before.
    let has_stopped = tale.stopped(net, f32::MAX).iter().any(|(i, _)| net.counts_as_service(*i));
    let is_cut = !tale.cut.is_empty() || !tale.offline.is_empty();
    let is_gear = |i: &usize| matches!(net.nodes[*i].kind, Kind::Gear { .. });
    let devices = tale.perhaps.iter().copied().filter(is_gear).collect();
    let said = [
        open(services, "services", ("goes on", "go on"), has_stopped),
        open(devices, "devices", ("is cut off", "are cut off"), is_cut),
    ];
    let said: Vec<String> = said.into_iter().flatten().collect();
    (!said.is_empty()).then(|| said.join(" "))
}

/// "Two plugs of the server are out.", when more than one is.
fn out_words(net: &Net, tale: &Tale) -> String {
    let mut leads: Vec<usize> = tale.upset.pulled.iter().copied().collect();
    leads.sort_unstable();
    let leads: Vec<_> = leads.iter().filter_map(|l| net.leads.get(*l)).collect();
    let n = capital(&count(leads.len()));
    let mut of: Vec<usize> = leads.iter().map(|l| l.to).collect();
    of.dedup();
    let name = |i: &usize| net.nodes.get(*i).map_or_else(String::new, |n| named(&n.name));
    match (leads.iter().all(|l| l.power), of.as_slice()) {
        (true, [one]) => format!("{n} plugs of {} are out.", name(one)),
        (true, [a, b]) => format!("The plugs of {} and {} are out.", name(a), name(b)),
        (true, _) => format!("{n} plugs are out."),
        _ if leads.iter().any(|l| l.power) => format!("{n} plugs and cables are out."),
        _ => format!("{n} cables are out."),
    }
}

/// How many other supplies keep a machine on whose plug is out.
fn other_supplies(net: &Net, tale: &Tale) -> usize {
    let Some(Mishap::Pulled(lead)) = tale.mishap else { return 0 };
    let Some(to) = net.leads.get(lead).filter(|l| l.power).map(|l| l.to) else { return 0 };
    if tale.upset.pulled.iter().any(|l| net.leads.get(*l).is_some_and(|l| l.to != to)) {
        return 0;
    }
    let has_several = matches!(net.nodes[to].kind, Kind::Gear { own_battery: false, .. } | Kind::Strip);
    let goes_on = tale.state.up[to] && has_several;
    let live = |(i, l): &(usize, &crate::net::Lead)| {
        l.power && l.to == to && !tale.upset.pulled.contains(i) && tale.state.up[l.from]
    };
    if goes_on { net.leads.iter().enumerate().filter(live).count() } else { 0 }
}

/// Whether the plug that was pulled is one of a transfer switch.
fn is_strip(net: &Net, tale: &Tale) -> bool {
    let Some(Mishap::Pulled(lead)) = tale.mishap else { return false };
    net.leads.get(lead).is_some_and(|l| net.nodes[l.to].kind == Kind::Strip)
}

/// "The till and the camera are cut off.", and what has only lost the internet apart from it.
fn cut_words(net: &Net, tale: &Tale) -> Option<String> {
    let said = |of: &[usize], what: &str| {
        let names: Vec<String> = of.iter().map(|i| named(&net.nodes[*i].name)).collect();
        Some(match names.len() {
            0 => return None,
            1 => format!("{} is {what}.", capital(&names[0])),
            2..=4 => format!("{} are {what}.", capital(&list(&names))),
            n => {
                let more = [names[..3].to_vec(), vec![format!("{} more", count(n - 3))]].concat();
                format!("{} devices are {what}: {}.", capital(&count(n)), list(&more))
            }
        })
    };
    let is_line = |n: &usize| net.nodes.get(*n).is_some_and(|n| n.kind == Kind::Line);
    // With the line itself all of it is gone, and what they are says more than their names.
    let kinds = tale.upset.broken.iter().any(is_line).then(|| offline_words(net, tale)).flatten();
    let offline = kinds.or_else(|| said(&tale.offline, "without internet"));
    let all: Vec<String> = [said(&tale.cut, "cut off"), offline].into_iter().flatten().collect();
    (!all.is_empty()).then(|| all.join(" "))
}

/// "The till, two computers and the camera are offline."
fn offline_words(net: &Net, tale: &Tale) -> Option<String> {
    use DeviceType::*;
    let mut kinds: Vec<(DeviceType, Vec<usize>)> = Vec::new();
    let is_used = |k: &DeviceType| {
        let gear = [PointOfSale, EndUser, Laptop, Mobile, Printer, Camera, Tv, GameConsole, IpPhone];
        let more = [SmartSpeaker, Iot, VideoRecorder, Server, Nas, card_terminal()];
        gear.contains(k) || more.contains(k)
    };
    for node in tale.offline.iter().copied() {
        let Some(kind) = net.nodes[node].sort.clone().filter(is_used) else { continue };
        match kinds.iter_mut().find(|k| k.0 == kind) {
            Some(own) => own.1.push(node),
            None => kinds.push((kind, vec![node])),
        }
    }
    // What stands at a counter is missed first.
    let rank = |k: &DeviceType| match k {
        PointOfSale => 0,
        k if *k == card_terminal() => 0,
        EndUser => 1,
        Laptop => 2,
        Mobile => 3,
        IpPhone => 4,
        Tv | GameConsole => 5,
        Printer => 6,
        Camera | VideoRecorder => 7,
        _ => 8,
    };
    kinds.sort_by_key(|k| rank(&k.0));
    let word = |kind: &DeviceType| match kind {
        PointOfSale => ("till", "tills"),
        k if *k == card_terminal() => ("card terminal", "card terminals"),
        EndUser => ("computer", "computers"),
        Laptop => ("laptop", "laptops"),
        Mobile => ("phone", "phones"),
        IpPhone => ("telephone", "telephones"),
        Tv => ("television", "televisions"),
        GameConsole => ("games console", "games consoles"),
        Printer => ("printer", "printers"),
        Camera => ("camera", "cameras"),
        VideoRecorder => ("recorder", "recorders"),
        Server => ("server", "servers"),
        Nas => ("file server", "file servers"),
        SmartSpeaker => ("speaker", "speakers"),
        _ => ("smart device", "smart devices"),
    };
    let total: usize = kinds.iter().map(|k| k.1.len()).sum();
    let mut parts: Vec<String> = kinds
        .iter()
        .take(4)
        .map(|(kind, all)| match all.len() {
            1 => format!("the {}", word(kind).0),
            n => format!("{} {}", count(n), word(kind).1),
        })
        .collect();
    let more: usize = kinds.iter().skip(4).map(|k| k.1.len()).sum();
    if more > 0 {
        parts.push(format!("{} more", count(more)));
    }
    let verb = if total == 1 { "is" } else { "are" };
    (total > 0).then(|| format!("{} {verb} offline.", capital(&list(&parts))))
}

/// What came back, in its order.
fn woken(net: &Net, tale: &Tale) -> String {
    let mut back: Vec<(f32, usize)> =
        (0..net.nodes.len()).filter_map(|i| tale.turn(i).filter(|t| t.1).map(|t| (t.0, i))).collect();
    back.sort_by(|a, b| a.0.total_cmp(&b.0));
    let names = |mended: bool| -> Vec<String> {
        back.iter()
            .filter(|(_, i)| tale.mended.contains(i) == mended)
            .filter_map(|(_, i)| net.nodes.get(*i))
            .filter(|n| matches!(n.kind, Kind::Gear { .. } | Kind::Ups { .. } | Kind::Line))
            .map(|n| named(&n.name))
            .collect()
    };
    // What went dark was counted without what it began with, and is so here.
    let (cause, gear) = (names(true), names(false));
    let services = back.iter().filter(|(_, i)| net.counts_as_service(*i)).count();
    let went = match gear.len() {
        0 if cause.is_empty() => return "Whoever noticed goes on where they were.".into(),
        0 => None,
        1..=3 => Some(list(&gear)),
        n => Some(format!("{} devices", count(n))),
    };
    let first = match went {
        Some(went) if !cause.is_empty() => format!("{}, then {went}", list(&cause)),
        Some(went) => went,
        None => list(&cause),
    };
    let then = match services {
        0 => String::new(),
        1 => ", and then the service that runs there".into(),
        n => format!(", and then the {} services", count(n)),
    };
    format!("First {first}{then}.")
}

/// A name in the middle of a sentence. What is written in capitals stays so.
fn lowered(name: &str) -> String {
    let first = name.split_whitespace().next().unwrap_or("");
    if first.chars().filter(|c| c.is_uppercase()).count() > 1 {
        name.to_owned()
    } else {
        let mut chars = name.chars();
        chars.next().map_or_else(String::new, |c| c.to_lowercase().chain(chars).collect())
    }
}

/// A name as it stands in a sentence. "Router" only says what it is, so that is the router. What
/// somebody has called their own, such as "my phone", stands as it is written.
fn named(name: &str) -> String {
    const WHERE: &[&str] = &[
        "study", "office", "kitchen", "hall", "attic", "living", "room", "bedroom", "garage", "basement",
        "cellar", "garden", "front", "back", "main", "core", "spare", "old", "new", "guest", "shop",
    ];
    let words: Vec<&str> = name.split_whitespace().collect();
    let is_word = |text: &str| crate::typed::device_word(text).is_some();
    // "Study PC", and not "Jonas phone".
    let placed = match words.as_slice() {
        [first @ .., last] => {
            is_word(last) && first.iter().all(|w| WHERE.contains(&w.to_lowercase().as_str()))
        }
        [] => false,
    };
    let says_what = !name.contains(|c: char| c.is_ascii_digit()) && (placed || is_word(name));
    if says_what { format!("the {}", lowered(name)) } else { name.to_owned() }
}

/// Something that would have helped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Advice {
    pub text: String,
    pub action: &'static str,
    pub device: usize,
    pub to: usize,
}

/// Looks for a machine that went dark although a UPS was near.
pub fn advice(net: &Net, tale: &Tale) -> Option<Advice> {
    tale.mishap?;
    let ups = net.nodes.iter().position(|n| matches!(n.kind, Kind::Ups { .. }))?;
    if !tale.state.up[ups] {
        return None;
    }
    let (device, node) = net
        .nodes
        .iter()
        .enumerate()
        .filter(|(i, n)| !tale.state.up[*i] && net.rest.up[*i] && matches!(n.kind, Kind::Gear { .. }))
        .max_by_key(|(i, _)| net.runs_on(*i))
        .filter(|(i, _)| net.runs_on(*i) > 0)?;
    // Only worth saying when it would have gone on.
    let tried = net.moved(device, ups);
    // Without a word about what it draws, nobody can say how long.
    let lasts = tried.minutes_of(ups, tried.load(ups, &tale.upset));
    let minutes = lasts.and_then(Lasts::minutes).filter(|m| *m >= 1.).map(crate::lasts::whole);
    let lasts = match minutes {
        Some(1) => ", for one minute without power".to_owned(),
        Some(minutes) => format!(", for {minutes} minutes without power"),
        None => " for a while without power".into(),
    };
    tried.solve(&tale.upset).up[device].then(|| Advice {
        text: format!("{} is not on the UPS. There it would go on{lasts}.", capital(&named(&node.name))),
        action: "Try it on the UPS",
        device,
        to: ups,
    })
}
