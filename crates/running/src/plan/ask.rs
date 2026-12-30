//! "What stops if…?" for a plan, and how much each thing carries.

use std::{
    collections::HashSet,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use nexmap_model::StartOrder;

use super::design::{Design, Is, Key};
use crate::{
    cut::Ways,
    net::Upset,
    what_if::{Fate, Outcome, what_if},
};

/// What is asked: what stops with these, seen so many minutes later.
#[derive(Clone, Debug)]
pub struct Ask {
    pub broken: Vec<Key>,
    /// The same, by their place among the things.
    pub at: Vec<usize>,
    /// When each thing stops, in minutes. Never is infinite, and so is what is off already.
    pub ends: Vec<f32>,
    /// Those that go on with less.
    pub less: HashSet<usize>,
    /// The nearest thing that each one that stops had to have.
    pub because: Vec<Option<usize>>,
    /// Batteries that are used, and how many minutes each lasts.
    pub batteries: Vec<(usize, f32)>,
    pub minute: f32,
    /// What runs on at once and has lost its way out or to the rest. See [`Self::and_cut`].
    pub cut: Vec<usize>,
    /// People who notice only that.
    pub cut_people: Vec<usize>,
}

/// A moment at which something stops.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    pub minute: f32,
    pub services: usize,
    pub machines: usize,
}

fn nodes(design: &Design, things: &[usize]) -> HashSet<usize> {
    let mut out: HashSet<usize> = things.iter().filter_map(|i| design.node(*i)).collect();
    for thing in things.iter().filter(|i| design.things.get(**i).is_some_and(|t| t.key == Key::Internet)) {
        // The internet is gone when every line is, and what runs out there is out of reach.
        let lines = design.things.iter().enumerate().filter(|(_, t)| t.is == Is::Line);
        out.extend(lines.filter_map(|(i, _)| design.node(i)));
        out.extend(design.children(*thing).iter().filter_map(|i| design.node(*i)));
    }
    out
}

fn ends_of(design: &Design, outcome: &Outcome) -> Vec<f32> {
    let end = |thing: usize| match design.node(thing).and_then(|n| outcome.fates.get(n)) {
        Some(Fate::Stops { after, .. }) => *after,
        _ => f32::INFINITY,
    };
    let mut ends: Vec<f32> = (0..design.things.len()).map(end).collect();
    // A machine that stands for many of the same has no node, and stops with all that is on it.
    for (at, thing) in design.things.iter().enumerate() {
        if design.node(at).is_none() && thing.key != Key::Nowhere && !design.children(at).is_empty() {
            let on = design.children(at).iter().filter(|i| !design.is_off(**i));
            ends[at] = on.map(|i| ends[*i]).reduce(f32::max).unwrap_or(f32::INFINITY);
        }
    }
    ends
}

impl Ask {
    /// Works out what stops with these things. `None` when none of them is there any more.
    pub fn new(design: &Design, broken: &[Key]) -> Option<Self> {
        let at: Vec<usize> = broken.iter().filter_map(|key| design.at(key)).collect();
        if at.is_empty() {
            return None;
        }
        let upset = Upset { broken: nodes(design, &at), ..Upset::default() };
        let outcome = what_if(&design.net, &upset);
        let mut ends = ends_of(design, &outcome);
        at.iter().for_each(|i| ends[*i] = 0.);
        let is_less = |i: &usize| design.node(*i).and_then(|n| outcome.fates.get(n)) == Some(&Fate::Less);
        let because = |thing: usize| match design.node(thing).and_then(|n| outcome.fates.get(n)) {
            Some(Fate::Stops { because: Some(cause), .. }) => design.thing_of(*cause),
            _ => None,
        };
        Some(Self {
            broken: at.iter().map(|i| design.things[*i].key.clone()).collect(),
            less: (0..design.things.len()).filter(is_less).collect(),
            because: (0..design.things.len()).map(because).collect(),
            batteries: outcome
                .batteries
                .iter()
                .filter_map(|(node, minutes)| Some((design.thing_of(*node)?, *minutes)))
                .collect(),
            ends,
            at,
            minute: 0.,
            cut: Vec::new(),
            cut_people: Vec::new(),
        })
    }

    /// The same, with what is cut off by it.
    pub fn and_cut(mut self, design: &Design, ways: &Ways) -> Self {
        // What stops with it passes nothing on either.
        let down = design.things.iter().enumerate().filter(|(i, _)| self.end(*i) <= 0. || design.is_off(*i));
        let mut cut = ways.without(down.filter_map(|(_, t)| t.key.device()), &HashSet::new());
        let before = ways.dark(&design.net);
        cut.devices.retain(|id| !before.devices.contains(id));
        cut.people.retain(|id| !before.people.contains(id));
        let at = |key: Key| design.at(&key).filter(|i| self.end(*i) > 0. && !design.is_off(*i));
        let mut devices: Vec<usize> = cut.devices.into_iter().filter_map(|id| at(Key::Device(id))).collect();
        let people = cut.people.into_iter().filter_map(|id| at(Key::Person(id)));
        let mut people: Vec<usize> = people.filter(|i| !self.end(*i).is_finite()).collect();
        for all in [&mut devices, &mut people] {
            all.sort_unstable();
            all.dedup();
        }
        (self.cut, self.cut_people) = (devices, people);
        self
    }

    /// Asks with all of that at once, for a design that is asked about once.
    pub fn whole(design: &Design, broken: &[Key]) -> Option<Self> {
        let ask = Self::new(design, broken)?;
        Some(match &design.document {
            Some(document) => ask.and_cut(design, &Ways::new(document)),
            None => ask,
        })
    }

    /// Whether somebody cannot go on, or sits at something that is cut off.
    pub fn notices(&self, person: usize) -> bool {
        self.end(person).is_finite() || self.cut_people.contains(&person)
    }

    /// Devices that stop as well, sooner or later.
    pub fn dark(&self, design: &Design) -> usize {
        let all = design.things.iter().enumerate().filter(|(i, _)| !self.is_broken(*i));
        all.filter(|(i, t)| matches!(t.is, Is::Machine(_)) && self.end(*i).is_finite()).count()
    }

    /// "5 services and one device stop with it, and 3 devices are cut off." Whoever says it in a
    /// sentence takes it from here.
    pub fn sentence(&self, design: &Design) -> String {
        let (now, later, _) = self.count(design);
        let (services, dark, cut) = (now + later, self.dark(design), self.cut.len());
        let some = |n: usize, one: &str| match n {
            0 => None,
            1 => Some(format!("one {one}")),
            n => Some(format!("{n} {one}s")),
        };
        let missing = design.missing();
        if let Some(why) = self.off_already(design) {
            return why;
        }
        let what: Vec<String> =
            [some(services, "service"), some(dark, "device")].into_iter().flatten().collect();
        let mut said = String::new();
        if !what.is_empty() {
            let least = if missing.is_some() { "at least " } else { "" };
            let verb = if services + dark == 1 { "stops" } else { "stop" };
            let with = if self.at.len() == 1 { "it" } else { "them" };
            said = format!("{least}{} {verb} with {with}", what.join(" and "));
            said[..1].make_ascii_uppercase();
        }
        let is = if cut == 1 { "is" } else { "are" };
        said = match (said.is_empty(), some(cut, "device")) {
            (true, None) if missing.is_some() => "Nothing else stops, as far as is written down.".into(),
            (true, None) => "Nothing else stops.".into(),
            (true, Some(cut)) => format!("Nothing stops, but {cut} {is} cut off."),
            (false, None) => format!("{said}."),
            (false, Some(cut)) => format!("{said}, and {cut} {is} cut off."),
        };
        missing.map_or(said.clone(), |why| format!("{said} {why}"))
    }

    /// What to say of a question about what is off already.
    pub fn off_already(&self, design: &Design) -> Option<String> {
        let why = design.off_words(*self.at.first()?)?;
        self.at.iter().all(|i| design.is_off(*i)).then(|| match self.at.len() {
            1 => format!("Nothing changes. {why}"),
            _ => "Nothing changes. All of them are off already.".into(),
        })
    }

    /// Whether a thing is asked about itself.
    pub fn is_broken(&self, thing: usize) -> bool {
        self.at.contains(&thing)
    }

    pub fn end(&self, thing: usize) -> f32 {
        self.ends.get(thing).copied().unwrap_or(f32::INFINITY)
    }

    /// The moments at which something stops, the first at once.
    pub fn moments(&self, design: &Design) -> Vec<Moment> {
        let mut times: Vec<f32> = self.ends.iter().copied().filter(|e| e.is_finite()).collect();
        times.push(0.);
        times.sort_by(f32::total_cmp);
        times.dedup();
        times
            .into_iter()
            .map(|minute| {
                let count = |want: &dyn Fn(&Is) -> bool| {
                    let all = design.things.iter().enumerate();
                    all.filter(|(i, t)| self.end(*i) == minute && !self.is_broken(*i) && want(&t.is)).count()
                };
                Moment {
                    minute,
                    services: count(&|is| *is == Is::Service),
                    machines: count(&|is| matches!(is, Is::Machine(_))),
                }
            })
            .filter(|m| m.minute == 0. || m.services + m.machines > 0)
            .collect()
    }

    /// Services that stop by the minute that is shown, that stop later, and that go on. Those that
    /// are off already are none of these.
    pub fn count(&self, design: &Design) -> (usize, usize, usize) {
        let asked = |i: usize| self.is_broken(i) || design.is_off(i);
        let ends = design.things.iter().enumerate().filter(|(i, t)| t.is == Is::Service && !asked(*i));
        ends.fold((0, 0, 0), |(now, later, on), (i, _)| match self.end(i) {
            e if e <= self.minute => (now + 1, later, on),
            e if e.is_finite() => (now, later + 1, on),
            _ => (now, later, on + 1),
        })
    }

    /// What somebody who cannot go on misses: the needs of theirs that are not met any more.
    pub fn missed(&self, design: &Design, person: usize) -> Vec<usize> {
        let Some(thing) = design.things.get(person) else { return Vec::new() };
        let gone = |i: &usize| self.end(*i).is_finite() || design.is_off(*i);
        let mut out: Vec<usize> = Vec::new();
        for need in thing.needs.iter().filter(|n| !n.optional) {
            let left = need.any.iter().filter(|i| !gone(i)).count();
            if left < (need.least as usize).min(need.any.len()) {
                out.extend(need.any.iter().filter(|i| gone(i)));
            }
        }
        // They sit at something that stops, or are cut off from what they use.
        if out.is_empty() {
            out.extend(self.because.get(person).copied().flatten());
        }
        out.dedup();
        out
    }

    /// Gear and services to start again: nothing before what it needs, then as somebody wished it,
    /// and what others wait for before the rest. Whoever shows an order takes it from here.
    pub fn back(&self, design: &Design) -> Vec<usize> {
        let depth = design.net.depth();
        let turn = |i: usize| design.node(i).and_then(|n| depth.get(n)).copied().unwrap_or(0);
        let mut all: Vec<usize> = (0..design.things.len())
            .filter(|i| self.end(*i).is_finite() && !design.is_off(*i))
            .filter(|i| matches!(design.things[*i].is, Is::Service | Is::Host | Is::Machine(_)))
            .filter(|i| design.things[*i].folded.is_none())
            .filter(|i| !matches!(design.things[*i].key, Key::Internet | Key::Nowhere))
            .collect();
        let waited = self.waited_for(design, &all);
        let mut wish: Vec<u8> = (0..design.things.len()).map(|i| wish_of(design, i)).collect();
        // A machine waits for power and for the network, so where anything has to be early, all
        // machines are.
        if all.iter().any(|i| wish[*i] < NO_WISH) {
            all.iter().filter(|i| matches!(design.things[**i].is, Is::Machine(_))).for_each(|i| wish[*i] = 0);
        }
        // What something needs has to be there before it, whatever is wished for that.
        for i in self.by_depth(design, &all) {
            for before in before(design, i) {
                wish[before] = wish[before].min(wish[i]);
            }
        }
        all.sort_by_key(|i| (wish[*i], !waited.contains(i), turn(*i), *i));
        all
    }

    /// Those that wait for the most others first, so that a wish goes all the way down.
    fn by_depth(&self, design: &Design, all: &[usize]) -> Vec<usize> {
        let depth = design.net.depth();
        let mut out = all.to_vec();
        let turn = |i: usize| design.node(i).and_then(|n| depth.get(n)).copied().unwrap_or(0);
        out.sort_by_key(|i| std::cmp::Reverse(turn(*i)));
        out
    }

    /// "You said that Files can wait, but Shop is to come first and needs it. So Files is started
    /// before Shop." Where what somebody wished and what is needed say two things.
    pub fn wish_words(&self, design: &Design) -> Option<String> {
        let all = self.back(design);
        let has_wish = |i: &&usize| design.start_order(**i).is_some();
        let mut seen: HashSet<usize> = HashSet::new();
        let mut found: Vec<(usize, usize)> = Vec::new();
        let mut early: Vec<usize> = all.iter().filter(has_wish).copied().collect();
        // Whatever was reached from an earlier one was looked at with a stricter wish.
        early.sort_by_key(|i| wish_of(design, *i));
        for own in early {
            let mut next = before(design, own);
            while let Some(at) = next.pop() {
                if at == own || !seen.insert(at) {
                    continue;
                }
                if design.start_order(at).is_some() && wish_of(design, at) > wish_of(design, own) {
                    found.push((at, own));
                }
                next.extend(before(design, at));
            }
        }
        found.retain(|(at, _)| all.contains(at));
        let (at, own) = *found.first()?;
        let when = |i: usize| match design.start_order(i) {
            Some(StartOrder::First) => "is to come first",
            Some(StartOrder::Soon) => "is to come soon",
            _ => "can wait",
        };
        let others = match found.len() - 1 {
            0 => String::new(),
            1 => " There is one more like that.".into(),
            n => format!(" There are {n} more like that."),
        };
        let (a, b) = (&design.things[at].name, &design.things[own].name);
        Some(format!(
            "You said that {a} {}, but {b} {} and needs it. So {a} is started before {b}.{others}",
            when(at),
            when(own)
        ))
    }

    /// The first of [`Self::back`]: those that others wait for. The rest comes back by itself,
    /// or in any order.
    pub fn first_back(&self, design: &Design) -> Vec<usize> {
        let all = self.back(design);
        let waited = self.waited_for(design, &all);
        all.into_iter().filter(|i| waited.contains(i)).collect()
    }

    fn waited_for(&self, design: &Design, all: &[usize]) -> HashSet<usize> {
        let mut out = HashSet::new();
        for own in all {
            out.extend(before(design, *own));
            if design.start_order(*own) == Some(StartOrder::First) {
                out.insert(*own);
            }
        }
        out.retain(|i| all.contains(i));
        // Whoever is waited for waits for others in turn, and they are in it by the same rule.
        out
    }

    /// Services among what has stopped that need each other, so that none can be the first.
    pub fn circles(&self, design: &Design) -> Vec<Vec<usize>> {
        let all = design.net.circles().into_iter();
        all.map(|own| own.into_iter().filter_map(|n| design.thing_of(n)).collect::<Vec<usize>>())
            .filter(|own| own.len() > 1 && own.iter().all(|i| self.end(*i).is_finite()))
            .collect()
    }

    /// "Films and Names need each other. Start them together, and look whether both are there."
    pub fn circle_words(&self, design: &Design) -> Option<String> {
        let all = self.circles(design);
        let first = all.first()?;
        let mut names: Vec<String> = first.iter().map(|i| design.things[*i].name.to_string()).collect();
        let more = names.len().saturating_sub(4);
        names.truncate(4);
        let last = if more > 0 { format!("{more} more") } else { names.pop().unwrap_or_default() };
        let others = match all.len() - 1 {
            0 => String::new(),
            1 => " There is another such circle.".into(),
            n => format!(" There are {n} more such circles."),
        };
        Some(format!(
            "{} and {last} need each other, so none can be the first. Start them together, and then look whether all of them are there.{others}",
            names.join(", ")
        ))
    }
}

/// What has to be there before a thing: what it is on, all the way down, and what it needs.
fn before(design: &Design, thing: usize) -> Vec<usize> {
    let mut out = design.above(thing);
    let needed = design.node(thing).map(|n| design.net.before(n)).unwrap_or_default();
    out.extend(needed.into_iter().filter_map(|n| design.thing_of(n)));
    out
}

const NO_WISH: u8 = 2;

/// The place of a wish among the others. Where there is none, it comes before what can wait.
fn wish_of(design: &Design, thing: usize) -> u8 {
    match design.start_order(thing) {
        Some(StartOrder::First) => 0,
        Some(StartOrder::Soon) => 1,
        Some(StartOrder::Later) => 3,
        _ => NO_WISH,
    }
}

/// How much each thing carries, worked out aside because it asks about every one of them.
#[derive(Clone, Debug, Default)]
pub struct Weights {
    /// Each with the services that stop with it, and how many people notice, the most first.
    pub all: Vec<(usize, usize, u32)>,
    /// By thing, those without which it stops.
    down: Vec<HashSet<usize>>,
    up: Vec<HashSet<usize>>,
}

impl Weights {
    /// Asks about every thing. It gives up when `stop` says so.
    pub fn new(design: &Design, stop: &Arc<AtomicBool>) -> Option<Self> {
        let count = design.things.len();
        let mut out =
            Self { all: Vec::with_capacity(count), down: vec![HashSet::new(); count], up: Vec::new() };
        out.up = vec![HashSet::new(); count];
        for at in 0..count {
            if stop.load(Ordering::Relaxed) {
                return None;
            }
            let is_none = matches!(design.things[at].is, Is::People(_)) || design.is_off(at);
            if is_none || design.things[at].folded.is_some() {
                continue;
            }
            let Some(ask) = Ask::new(design, &[design.things[at].key.clone()]) else { continue };
            let (mut services, mut people) = (0, 0u32);
            for (i, thing) in design.things.iter().enumerate().filter(|(i, _)| *i != at) {
                if ask.end(i).is_finite() {
                    out.up[at].insert(i);
                    out.down[i].insert(at);
                    match thing.is {
                        Is::Service => services += 1,
                        Is::People(n) => people = people.saturating_add(n),
                        _ => {}
                    }
                }
            }
            if services > 0 || people > 0 {
                out.all.push((at, services, people));
            }
        }
        out.all.sort_by_key(|(i, services, people)| (std::cmp::Reverse((*people, *services)), *i));
        Some(out)
    }

    /// What a thing stops without.
    pub fn down(&self, thing: usize) -> Option<&HashSet<usize>> {
        self.down.get(thing)
    }

    /// What stops with a thing.
    pub fn up(&self, thing: usize) -> Option<&HashSet<usize>> {
        self.up.get(thing)
    }
}

/// What would help, in one or two sentences. Nothing when little hangs on it.
pub fn advice(design: &Design, ask: &Ask) -> Option<String> {
    let [broken] = ask.at.as_slice() else { return None };
    let own = design.things.get(*broken)?;
    let services: Vec<usize> = (0..design.things.len())
        .filter(|i| design.things[*i].is == Is::Service && !ask.is_broken(*i) && ask.end(*i).is_finite())
        .collect();
    if services.len() < 2 {
        return None;
    }
    let name = &own.name;
    // Of what stops, what most of the others there need.
    let heaviest = || {
        let on = |i: &usize| design.above(*i).contains(broken);
        let lost = |i: usize| design.users(i).iter().filter(|u| ask.end(**u).is_finite()).count();
        let best = services
            .iter()
            .filter(|i| on(i))
            .map(|i| (lost(*i), *i))
            .max_by_key(|(n, i)| (*n, usize::MAX - i));
        best.filter(|(n, _)| *n > 1).map(|(_, i)| design.things[i].name.clone())
    };
    Some(match own.is {
        Is::Power(None) => {
            let bare = design.things.iter().enumerate().find(|(i, t)| {
                matches!(t.is, Is::Machine(_)) && !design.children(*i).is_empty() && ask.end(*i) == 0.
            });
            match (bare, ask.batteries.iter().map(|b| b.1).reduce(f32::min)) {
                (Some((_, machine)), _) => format!(
                    "{} is not on a battery. A UPS under it would keep what runs there going for a while.",
                    machine.name
                ),
                (None, Some(minutes)) => format!(
                    "The first battery is empty after {}. That is the time to shut things down in good order.",
                    crate::lasts::long(minutes)
                ),
                (None, None) => return None,
            }
        }
        Is::Power(Some(_)) | Is::Strip(_) => {
            format!("Everything here hangs on {name}. A second supply for the busiest machine would keep it going.")
        }
        Is::Line => match design.count(|i| *i == Is::Line) {
            1 => "There is one line. A second one of another kind, such as a mobile line, would keep what needs the internet going.".into(),
            _ => return None,
        },
        Is::Machine(_) | Is::Host => match heaviest() {
            Some(first) => format!(
                "Nothing takes over from {name}. Start with {first}, which most of the rest needs, and run it in two places.",
            ),
            None => format!("Nothing takes over from {name}. A second place to run it would."),
        },
        Is::Service => format!(
            "There is one {name}. A second one on another machine, joined as “one of these”, would keep the rest going.",
        ),
        Is::People(_) => return None,
    })
}
