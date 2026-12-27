//! What stops, on the Sheet: worked out as everywhere else, by the services and what they need
//! and by the way the network goes, and said in a line.

use std::collections::HashSet;

use nexmap_model::Id;
use nexmap_plan::blast::{StressTest, Target};
use nexmap_running::plan::{Ask, Is, Key};

use super::read::Facts;
use crate::names::{few, plural, plural_as};

/// What goes with one piece of gear.
#[derive(Clone, Debug, PartialEq)]
pub struct Toll {
    pub thing: usize,
    pub services: usize,
    /// Devices that lose their way out or each other.
    pub cut: usize,
    /// Which, by the names of some.
    pub words: String,
    /// Those that are cut off.
    gone: Vec<usize>,
}

impl Toll {
    pub fn count_words(&self) -> String {
        if self.services > 0 { format!("{} stop", self.services) } else { format!("{} cut off", self.cut) }
    }

    pub fn share(&self, of: &Tolls) -> f64 {
        let part = |n: usize, all: usize| if all == 0 { 0. } else { (n as f64 / all as f64).min(1.) };
        if self.services > 0 { part(self.services, of.services) } else { part(self.cut, of.devices) }
    }
}

/// What stops when several things fail at once: a pair, a rack, a place or a feed.
#[derive(Clone, Debug, PartialEq)]
pub struct Wide {
    pub name: String,
    /// What fails, by its place among the things.
    pub things: Vec<usize>,
    pub services: usize,
    /// Devices that are cut off, without those that fail.
    pub cut: usize,
    pub words: String,
}

impl Wide {
    pub fn count_words(&self) -> String {
        match (self.services, self.cut) {
            (0, 0) => "0 stop".into(),
            (0, n) => format!("{n} cut off"),
            (n, _) => format!("{n} stop"),
        }
    }
}

/// What takes the most with it, the worst first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tolls {
    pub all: Vec<Toll>,
    /// Where no single thing takes much: the worst pair, the worst rack or place, and the feeds.
    pub wide: Vec<Wide>,
    /// For each of [`Facts::parts`] how many services stop and how many devices are cut off
    /// without it.
    pub parts: Vec<(usize, usize)>,
    /// The most services that any one thing takes.
    pub most: usize,
    /// Why all of it is too low, when something is known to be missing.
    pub missing: Option<String>,
    services: usize,
    devices: usize,
}

impl Tolls {
    /// Asks about all the gear that anything could hang on.
    pub fn new(f: &Facts) -> Self {
        let design = &f.design;
        let known: Vec<(usize, usize)> = {
            let gear = f.gear.iter().filter(|g| {
                g.services > 0 || f.batteries.iter().any(|b| f.gear[b.gear].id == g.id) || !g.down.is_empty()
            });
            let things = gear.filter_map(|g| g.thing);
            let count = |thing: usize| {
                let ask = Ask::new(design, &[design.things[thing].key.clone()])?;
                let (now, later, _) = ask.count(design);
                Some((thing, now + later))
            };
            things.filter_map(count).collect()
        };
        let mut out = Self {
            services: design.count(|is| *is == Is::Service),
            devices: f.gear.len(),
            missing: design.missing(),
            most: known.iter().map(|w| w.1).max().unwrap_or(0),
            ..Self::default()
        };
        let test = design.document.as_ref().map(StressTest::new);
        let lines: HashSet<usize> = f.ways.iter().flat_map(|w| w.chain.clone()).collect();
        for (i, own) in f.gear.iter().enumerate() {
            let Some(thing) = own.thing.filter(|_| !lines.contains(&i)) else { continue };
            let services = known.iter().find(|w| w.0 == thing).map_or(0, |w| w.1);
            let mut gone: Vec<usize> = test
                .as_ref()
                .filter(|_| !own.down.is_empty())
                .map(|t| cut_off(t, &own.id).iter().filter_map(|id| f.at(id)).collect())
                .unwrap_or_default();
            gone.sort_unstable();
            // What takes one thing with it says little. One of three is much, though.
            let many = services > 1 || gone.len() > 1;
            if many || (services == 1 && out.services < 6) {
                out.all.push(Toll { thing, services, cut: gone.len(), words: String::new(), gone });
            }
        }
        let share: Vec<f64> = out.all.iter().map(|t| t.share(&out)).collect();
        let mut order: Vec<usize> = (0..out.all.len()).collect();
        let runs = |i: usize| out.all[i].services > 0;
        order.sort_by(|a, b| runs(*b).cmp(&runs(*a)).then(share[*b].total_cmp(&share[*a])).then(a.cmp(b)));
        let mut all: Vec<Toll> = order.into_iter().map(|i| out.all[i].clone()).collect();
        for toll in all.iter_mut().take(8) {
            toll.words = words_of(f, toll);
        }
        out.all = all;
        out.widen(f, test.as_ref());
        out
    }

    /// The share of the whole that several things at once take.
    pub fn share_of(&self, wide: &Wide) -> f64 {
        let part = |n: usize, all: usize| if all == 0 { 0. } else { (n as f64 / all as f64).min(1.) };
        if wide.services > 0 { part(wide.services, self.services) } else { part(wide.cut, self.devices) }
    }

    /// What fails together, where it says more than each thing alone.
    fn widen(&mut self, f: &Facts, test: Option<&StressTest>) {
        let design = &f.design;
        let ask = |things: &[usize]| -> (usize, usize) {
            let keys: Vec<Key> = things.iter().map(|t| design.things[*t].key.clone()).collect();
            let services = Ask::new(design, &keys).map_or(0, |a| {
                let (now, later, _) = a.count(design);
                now + later
            });
            let ids: Vec<&Id> = keys.iter().filter_map(Key::device).collect();
            let passes = |id: &&Id| f.at(id).is_some_and(|g| !f.gear[g].down.is_empty());
            let cut = test.filter(|_| ids.iter().any(passes)).map_or(0, |t| {
                let gone = t.fail(ids.iter().copied(), &Target::default()).isolated;
                gone.iter().filter(|id| f.at(id).is_some() && !ids.contains(id)).count()
            });
            (services, cut)
        };
        let things = |part: &super::read::Part| -> Vec<usize> {
            part.gear.iter().filter_map(|g| f.gear[*g].thing).collect()
        };
        if f.parts.len() > 1 {
            // What is called by one thing is said of that thing, with the same numbers as at the foot.
            let of = |p: &super::read::Part| match p.head.and_then(|g| f.gear[g].thing) {
                Some(head) => ask(&[head]),
                None => ask(&things(p)),
            };
            self.parts = f.parts.iter().map(of).collect();
        }
        if self.all.len() >= 5 {
            return;
        }
        let made = |name: String, things: Vec<usize>, (services, cut): (usize, usize), words: String| Wide {
            name,
            things,
            services,
            cut,
            words,
        };
        let pairs = f.pairs.iter().map(|p| (p, ask(&p.things)));
        if let Some((pair, count)) = pairs.max_by_key(|(_, c)| (c.0, c.1)).filter(|(_, c)| c.0 + c.1 > 1) {
            let words = match count {
                (0, _) => "Each stands in for the other, so both have to go.".into(),
                (_, 0) => "Both have to go for that.".into(),
                (_, n) => format!("Both have to go for that. {n} devices are cut off"),
            };
            self.wide.push(made(pair.name.clone(), pair.things.clone(), count, words));
        }
        // Of places and racks the worst, unless one is nearly everything.
        // Nor what one thing in it does by itself.
        let alone = |part: &super::read::Part, count: (usize, usize)| {
            let own = things(part);
            self.all.iter().any(|t| own.contains(&t.thing) && t.services >= count.0 && t.cut >= count.1)
        };
        let all = f.parts.iter().zip(&self.parts).enumerate();
        let all = all.filter(|(_, (p, c))| !alone(p, **c));
        let some =
            all.filter(|(_, (p, c))| p.gear.len() > 1 && p.gear.len() * 2 < f.gear.len() && c.0 + c.1 > 0);
        if let Some((at, (part, count))) = some.max_by_key(|(i, (_, c))| (c.0, c.1, std::cmp::Reverse(*i))) {
            let kinds = f.kinds(part.gear.iter().copied());
            let alike = self.parts.iter().enumerate().filter(|(i, c)| *i != at && *c == count).count();
            let words = match alike {
                0 => kinds,
                n => format!("{kinds}. {} as much", plural_as(n, "other takes", "others take")),
            };
            self.wide.push(made(part.name.clone(), things(part), *count, words));
        }
        for feed in &f.feeds {
            let count = ask(&feed.things);
            let words = if count == (0, 0) { feed.fine } else { "Not everything has the other feed." };
            self.wide.push(made(feed.name.clone(), feed.things.clone(), count, words.into()));
        }
    }
}

fn cut_off(test: &StressTest, id: &Id) -> HashSet<Id> {
    test.fail([id], &Target::default()).isolated
}

fn words_of(f: &Facts, toll: &Toll) -> String {
    let design = &f.design;
    let cut = match toll.cut {
        0 => String::new(),
        1 => "1 device is cut off".to_owned(),
        n => format!("{n} devices are cut off"),
    };
    if toll.services == 0 {
        // All that there is needs no list.
        let lines: HashSet<usize> = f.ways.iter().flat_map(|w| w.chain.iter().copied()).collect();
        if toll.gone.len() > 4 && toll.gone.len() + 1 + lines.len() >= f.gear.len() {
            return "Everything else here.".into();
        }
        return f.those(&toll.gone);
    }
    let Some(ask) = Ask::new(design, &[design.things[toll.thing].key.clone()]) else { return cut };
    // Those that most others need are named first.
    let mut lost: Vec<usize> = (0..design.things.len())
        .filter(|i| design.things[*i].is == Is::Service && !ask.is_broken(*i) && ask.end(*i).is_finite())
        .collect();
    lost.sort_by_key(|i| (std::cmp::Reverse(design.users(*i).len()), *i));
    let names: Vec<String> = lost.iter().map(|i| design.things[*i].name.to_string()).collect();
    let mut out = few(&names, 4);
    if !cut.is_empty() {
        out += &format!(". {cut}");
    }
    out
}

/// What a power cut does to what is on a battery, as far as the design says.
pub fn cut_words(f: &Facts, battery: usize) -> String {
    let design = &f.design;
    let own = &f.batteries[battery];
    let Some(ask) = Ask::new(design, &[Key::Mains]) else { return String::new() };
    let name = |g: &usize| f.gear[*g].name.clone();
    let on: Vec<usize> = own
        .feeds
        .iter()
        .map(|(g, _)| *g)
        .filter(|g| f.gear[*g].thing.is_some_and(|t| ask.end(t) > 0.))
        .collect();
    if on.is_empty() {
        return String::new();
    }
    // What they are reached through, up to the way in.
    let mut through: Vec<usize> = Vec::new();
    for g in &on {
        let mut at = *g;
        while let Some((up, _)) = &f.gear[at].up {
            if !through.contains(up) {
                through.push(*up);
            }
            at = *up;
        }
    }
    let dark = |g: &usize| f.gear[*g].thing.is_some_and(|t| ask.end(t) <= 0.) && !on.contains(g);
    let gone: Vec<usize> = through.into_iter().filter(dark).collect();
    let lasts = match own.minutes {
        Some(m) if m >= 90. => format!(" for about {:.0} hours", m / 60.),
        Some(m) => format!(" for about {}", plural(m as usize, "minute")),
        None => String::new(),
    };
    let some = |all: &[usize]| list(&all.iter().map(name).collect::<Vec<_>>(), 4);
    let mut out =
        format!("In a power cut {} {} on{lasts}", some(&on), if on.len() == 1 { "goes" } else { "go" });
    if gone.is_empty() {
        out += ".";
    } else {
        // Reached by whoever stands beside them, but not by the rest of the network.
        let first = f.gear[on[0]].up.as_ref().map(|u| u.0);
        out += &format!(
            ", but {} {} as far as is written down.",
            some(&gone),
            if gone.len() == 1 { "is in the wall" } else { "are in the wall" }
        );
        if first.is_some_and(|f| gone.contains(&f)) {
            out += &format!(" Then nobody reaches {}.", if on.len() == 1 { "it" } else { "them" });
        }
    }
    if own.minutes.is_none() {
        out += " How long it lasts is not written down.";
    }
    out
}

/// "A, B and C", or "A, B and 7 more"
fn list(words: &[String], most: usize) -> String {
    match words {
        [some @ .., last] if words.len() <= most && !some.is_empty() => {
            format!("{} and {last}", some.join(", "))
        }
        _ => few(words, most),
    }
}

/// How something is while others are gone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    On,
    /// Asked about.
    Broken,
    /// Stopped with it.
    Off,
    /// Stops after so many minutes.
    Later(f32),
    /// Runs, and has no way to the rest.
    Cut,
}

/// The question what stops, and its answer.
#[derive(Clone, Debug)]
pub struct Stops {
    pub ask: Ask,
    /// What all that fails is called together, such as a rack or a feed.
    pub called: Option<String>,
    cut: HashSet<usize>,
}

impl Stops {
    /// `None` when none of it is there any more.
    pub fn new(f: &Facts, broken: &[Key]) -> Option<Self> {
        let design = &f.design;
        let ask = Ask::new(design, broken)?;
        // What stops with it passes nothing on either.
        let gone: Vec<&Id> = f
            .gear
            .iter()
            .filter(|g| g.thing.is_some_and(|t| ask.is_broken(t) || ask.end(t) <= 0.))
            .map(|g| &g.id)
            .collect();
        let test = design.document.as_ref().filter(|_| !gone.is_empty()).map(StressTest::new);
        let isolated = test.map(|t| t.fail(gone, &Target::default()).isolated).unwrap_or_default();
        let cut = isolated.iter().filter_map(|id| f.gear[f.at(id)?].thing).collect();
        Some(Self { ask, called: None, cut })
    }

    pub fn state(&self, thing: usize) -> State {
        if self.ask.is_broken(thing) {
            return State::Broken;
        }
        match self.ask.end(thing) {
            end if end <= self.ask.minute => State::Off,
            end if end.is_finite() => State::Later(end),
            _ if self.cut.contains(&thing) => State::Cut,
            _ => State::On,
        }
    }

    /// "Without vault", and what follows from it.
    pub fn words(&self, f: &Facts) -> (String, String) {
        let design = &f.design;
        let name = |i: usize| design.things[i].name.to_string();
        let names: Vec<String> = self.ask.at.iter().map(|i| name(*i)).collect();
        let (now, later, on) = self.ask.count(design);
        let mut parts = Vec::new();
        if now + later + on > 0 {
            let verb = if now == 1 { "service stops" } else { "services stop" };
            let missing = design.missing().is_some();
            let mut line = match (now + later, missing) {
                (0, false) => "No service stops".into(),
                (0, true) => "No service stops, as far as is written down".into(),
                (_, true) => format!("At least {now} {verb}"),
                _ => format!("{now} {verb}"),
            };
            if later > 0 {
                line += &format!(" at once and {later} later");
            }
            parts.push(format!("{line}, {on} {} on.", if on == 1 { "goes" } else { "go" }));
        }
        let stops = |g: &&super::read::Gear| {
            g.thing.is_some_and(|t| !self.ask.is_broken(t) && self.ask.end(t) <= self.ask.minute)
        };
        let gone = f.gear.iter().filter(stops).count();
        let cut = plural_as(self.cut.len(), "device is", "devices are");
        parts.extend(match (gone, self.cut.len()) {
            (0, 0) => None,
            (0, _) => Some(format!("{cut} cut off.")),
            (n, 0) => Some(format!("{} with it.", plural_as(n, "device stops", "devices stop"))),
            (n, _) => {
                let first = plural_as(n, "device stops", "devices stop");
                Some(format!("{first} with it, and {} cut off.", plural_as(self.cut.len(), "is", "are")))
            }
        });
        let mut order: Vec<String> = if self.ask.at.iter().any(|i| design.things[*i].key == Key::Internet) {
            Vec::new()
        } else {
            let back = self.ask.first_back(design);
            // A cable tray or a feed is no thing that one starts.
            back.into_iter().filter(|i| self.called.is_none() || !self.ask.is_broken(*i)).map(name).collect()
        };
        // A battery or a line is no gear that waits for others, and still the first to be there.
        let first = self.ask.at[0];
        let is_source = !self.ask.back(design).contains(&first);
        let is_line = self.ask.at.iter().any(|i| design.things[*i].key == Key::Internet);
        if self.called.is_none()
            && !is_line
            && !self.ask.back(design).is_empty()
            && (is_source || order.is_empty())
        {
            order.insert(0, names[0].clone());
        }
        order.truncate(5);
        // Of one thing there is no order.
        if order.len() > 1 || self.called.is_none() && !order.is_empty() {
            parts.push(format!("Afterwards start with {}.", order.join(", then ")));
        }
        parts.extend(self.ask.circle_words(design));
        parts.extend(design.missing());
        if parts.is_empty() {
            parts.push("Nothing else stops, as far as is written down.".into());
        }
        let what = self.called.clone().unwrap_or_else(|| list(&names, 3));
        (format!("Without {what}"), parts.join(" "))
    }
}

/// Asks about every thing, for the foot of the Sheet.
pub fn weigh(f: &Facts) -> Tolls {
    Tolls::new(f)
}
