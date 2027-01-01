//! What stops, on the Sheet: worked out as everywhere else, by the services and what they need
//! and by the way the network goes, and said in a line.

use std::collections::{HashMap, HashSet};

use nexmap_running::{
    lasts::Lasts,
    plan::{Ask, Carries, Is, Key, Standing, ask_each},
};

use super::read::Facts;
use crate::names::{few, plural_as};

/// What goes with one piece of gear.
#[derive(Clone, Debug, PartialEq)]
pub struct Toll {
    pub thing: usize,
    pub how: Carries,
    /// Which, by the names of some.
    pub words: String,
    /// Of how many things the design leaves open whether they stop too, or are cut off.
    pub open: usize,
}

/// "3 stop, 1 not known"
fn count_words(how: &Carries, open: usize) -> String {
    match (open, how.is_none()) {
        (0, _) => how.words(),
        // "0 stop" would say that nothing does.
        (_, true) => "not known".into(),
        (n, false) => format!("{}, {n} not known", how.words()),
    }
}

impl Toll {
    pub fn count_words(&self) -> String {
        count_words(&self.how, self.open)
    }

    pub fn share(&self, of: &Tolls) -> f64 {
        of.part(&self.how)
    }
}

/// What stops when several things fail at once: a pair, a rack, a place or a feed.
#[derive(Clone, Debug, PartialEq)]
pub struct Wide {
    pub name: String,
    /// What fails, by its place among the things.
    pub things: Vec<usize>,
    pub how: Carries,
    pub words: String,
    /// Of how many things the design leaves open whether they stop too, or are cut off.
    pub open: usize,
}

impl Wide {
    pub fn count_words(&self) -> String {
        count_words(&self.how, self.open)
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
    /// The most services that any one thing takes, and the most devices.
    pub most: (usize, usize),
    /// Why all of it is too low, when something is known to be missing.
    pub missing: Option<String>,
    /// What has no power before anything stops.
    pub off: Option<String>,
    /// That all of it is planned, or how much is, or is out of use, and does not count.
    pub planned: Option<String>,
    /// What all of it takes for granted.
    pub granted: Option<String>,
    /// The single things with which the design leaves open what else stops or is cut off.
    open: Vec<usize>,
    services: usize,
    devices: usize,
}

impl Tolls {
    /// Asks about all the gear that anything could hang on.
    pub fn new(f: &Facts) -> Self {
        let design = &f.design;
        let gives = |thing: usize| matches!(design.things[thing].is, Is::Power(_) | Is::Strip(_));
        let count = |thing: usize, ask: &Ask| {
            let how = Carries { thing, ..ask.carries(design) };
            let open = ask.open_answer(design).map_or(0, |o| o.0);
            (how, gone_with(f, ask), open)
        };
        let known: HashMap<usize, (Carries, Vec<usize>, usize)> = {
            // Also what runs nothing itself and is used by what does, such as a file server.
            let joins = design.net.joins();
            let leans = |thing: usize| {
                gives(thing)
                    || !design.users(thing).is_empty()
                    || !design.children(thing).is_empty()
                    || design.node(thing).is_some_and(|n| joins.contains(&n))
            };
            let gear =
                f.gear.iter().filter(|g| g.services > 0 || g.thing.is_some_and(leans) || !g.down.is_empty());
            let things = gear.filter_map(|g| g.thing).filter(|t| !design.is_off(*t));
            let things: Vec<usize> = things.collect();
            let found = ask_each(design, &things, &crate::progress::stopper(), count);
            crate::progress::check();
            found.unwrap_or_default().into_iter().collect()
        };
        let mut out = Self {
            services: design.count(|is| *is == Is::Service),
            devices: f.gear.len(),
            missing: design.missing(),
            off: design.without_power(),
            planned: design.uncounted_words(),
            granted: design.granted_words(),
            most: (
                known.values().map(|w| w.0.services).max().unwrap_or(0),
                known.values().map(|w| w.0.dark.max(w.0.lost).max(w.1.len())).max().unwrap_or(0),
            ),
            open: known.iter().filter(|(_, w)| w.2 > 0).map(|(thing, _)| *thing).collect(),
            ..Self::default()
        };
        let lines: HashSet<usize> = f.ways.iter().flat_map(|w| w.chain.clone()).collect();
        for (i, own) in f.gear.iter().enumerate() {
            let Some(thing) = own.thing.filter(|_| !lines.contains(&i)) else { continue };
            let (how, gone, open) = known.get(&thing).cloned().unwrap_or_default();
            // What takes one thing with it says little. One of three is much, though.
            let many = how.services > 1 || how.lost.max(gone.len()) > 1 || how.dark > 1;
            // Whatever a strip takes goes with the UPS that it is plugged into.
            let same = |up: &usize| {
                known.get(up).is_some_and(|w| w.0.services >= how.services && w.0.dark >= how.dark)
            };
            if matches!(design.things[thing].is, Is::Strip(_)) && design.things[thing].feeds.iter().any(same)
            {
                continue;
            }
            if many || (how.services == 1 && out.services < 6) {
                out.all.push(Toll { thing, how, words: String::new(), open });
            }
        }
        // In the same order as wherever it is listed.
        out.all.sort_by_key(|t| (t.how.rank(), t.thing));
        for toll in out.all.iter_mut().take(8) {
            toll.words = words_of(f, toll.thing);
        }
        // That nothing takes much with it is said of every device, also of those that nothing hangs on.
        if out.open.is_empty() && out.alone().is_some() {
            let others = f.gear.iter().filter_map(|g| g.thing);
            let others: Vec<usize> =
                others.filter(|t| !known.contains_key(t) && !design.is_off(*t)).collect();
            let is_open = |_, ask: &Ask| ask.open_answer(design).is_some();
            let found = ask_each(design, &others, &crate::progress::stopper(), is_open);
            crate::progress::check();
            let found = found.unwrap_or_default().into_iter();
            out.open.extend(found.filter(|(_, is_open)| *is_open).map(|(thing, _)| thing));
        }
        out.open.sort_unstable();
        out.widen(f);
        out
    }

    /// Whether it is not known what goes with something that is not among the first `shown`. That may
    /// be as much as what these take.
    pub fn hides_open(&self, shown: usize) -> bool {
        let is_shown = |thing: &usize| self.all.iter().take(shown).any(|t| t.thing == *thing);
        !self.all.is_empty() && self.open.iter().any(|t| !is_shown(t))
    }

    /// What to say beside a list of the first `shown`: how many more there are, and if that is all.
    pub fn most_words(&self, shown: usize) -> Option<String> {
        if self.all.is_empty() {
            return None;
        }
        let most = (self.all.len() > shown)
            .then(|| format!("The {shown} that take the most, of {}", self.all.len()));
        match (most, self.hides_open(shown)) {
            (most, false) => most.map(|most| format!("{most}.")),
            (None, true) => Some("That is as far as is known.".into()),
            (Some(most), true) => Some(format!("{most}, as far as is known.")),
        }
    }

    /// What can be said of every single device, where none of them takes much with it.
    pub fn alone(&self) -> Option<&'static str> {
        match self.most {
            _ if !self.all.is_empty() => None,
            (0, 0) => Some("No single device takes anything else with it."),
            (0, 1) => Some("No single device takes more than one other with it."),
            (1, 0) => Some("No single device takes more than one service with it."),
            (1, 1) => Some("No single device takes more than one service or device with it."),
            _ => None,
        }
    }

    /// The same as it is told: that nothing is known of is no all-clear.
    pub fn alone_words(&self) -> Option<String> {
        let words = self.alone()?;
        Some(match words.strip_prefix("No ").filter(|_| !self.open.is_empty()) {
            Some(rest) => format!("As far as is known, no {rest}"),
            None => words.into(),
        })
    }

    /// The share of the whole that several things at once take.
    pub fn share_of(&self, wide: &Wide) -> f64 {
        self.part(&wide.how)
    }

    /// Of the services where some stop, and of the devices otherwise.
    fn part(&self, how: &Carries) -> f64 {
        let part = |n: usize, all: usize| if all == 0 { 0. } else { (n as f64 / all as f64).min(1.) };
        if how.services > 0 {
            part(how.services, self.services)
        } else {
            part(how.dark.max(how.lost), self.devices)
        }
    }

    /// What fails together, where it says more than each thing alone.
    fn widen(&mut self, f: &Facts) {
        let design = &f.design;
        // Also what is not known then, by its number and in words.
        type Answer = (Carries, Option<(usize, String)>);
        let asks = |things: &[usize]| {
            let keys: Vec<Key> = things.iter().map(|t| design.things[*t].key.clone()).collect();
            Ask::new(design, &keys)
        };
        let ask = |things: &[usize]| -> Answer {
            let ask = asks(things);
            ask.map_or_else(Default::default, |ask| (ask.carries(design), ask.open_answer(design)))
        };
        let things = |part: &super::read::Part| -> Vec<usize> {
            part.gear.iter().filter_map(|g| f.gear[*g].thing).collect()
        };
        // What is called by one thing is said of that thing, with the same numbers as at the foot.
        let asked = |part: &super::read::Part| match part.head.and_then(|g| f.gear[g].thing) {
            Some(head) => vec![head],
            None => things(part),
        };
        if f.parts.len() > 1 {
            self.parts =
                f.parts.iter().map(|p| ask(&asked(p)).0).map(|how| (how.services, how.lost)).collect();
        }
        if self.all.len() >= 5 {
            return;
        }
        let made = |name: String, things: Vec<usize>, (how, open): Answer, words: String| {
            let (open, why) = open.unwrap_or_default();
            Wide { name, things, how, words: and_then(words, &why), open }
        };
        let lost = |how: &Carries| how.services + how.lost;
        let pairs = f.pairs.iter().map(|p| (p, ask(&p.things)));
        if let Some((pair, how)) =
            pairs.min_by_key(|(p, how)| (how.0.rank(), p.things.clone())).filter(|(_, how)| lost(&how.0) > 1)
        {
            let words = match how.0.services {
                0 => "Each stands in for the other, so both have to go.".into(),
                _ => "Both have to go for that.".into(),
            };
            self.wide.push(made(pair.name.clone(), pair.things.clone(), how, words));
        }
        // Of places and racks the worst, unless one is nearly everything.
        // Nor what one thing in it does by itself.
        let alone = |part: &super::read::Part, count: (usize, usize)| {
            let own = things(part);
            self.all
                .iter()
                .any(|t| own.contains(&t.thing) && t.how.services >= count.0 && t.how.lost >= count.1)
        };
        let all = f.parts.iter().zip(&self.parts).enumerate();
        let all = all.filter(|(_, (p, c))| !alone(p, **c));
        let some =
            all.filter(|(_, (p, c))| p.gear.len() > 1 && p.gear.len() * 2 < f.gear.len() && c.0 + c.1 > 0);
        if let Some((at, (part, count))) = some.max_by_key(|(i, (_, c))| (c.0, c.1, std::cmp::Reverse(*i))) {
            let own = asked(part);
            let how = ask(&own);
            // Of one thing it is what goes with it, and of a place what stands there.
            let kinds = match asks(&own).filter(|_| part.head.is_some()) {
                Some(ask) => certain_of(f, &ask),
                None => f.kinds(part.gear.iter().copied()),
            };
            let alike = self.parts.iter().enumerate().filter(|(i, c)| *i != at && *c == count).count();
            let words = match alike {
                0 => kinds,
                n => format!(
                    "{}. {} as much",
                    kinds.trim_end_matches('.'),
                    plural_as(n, "other takes", "others take")
                ),
            };
            self.wide.push(made(part.name.clone(), own, how, words));
        }
        for feed in &f.feeds {
            // What the racks know of the feeds, no cord tells.
            let how = Carries { dark: feed.dark, ..ask(&feed.things).0 };
            // One UPS or one strip that is the whole feed is said already.
            let said = |t: &Toll| {
                feed.things.contains(&t.thing)
                    && (t.how.services, t.how.lost) == (how.services, how.lost)
                    && t.how.dark >= feed.dark
            };
            if !feed.is_open && self.all.iter().any(said) {
                continue;
            }
            let words = if lost(&how) == 0 { feed.fine.clone() } else { feed.bad.clone() };
            let own = made(feed.name.clone(), feed.things.clone(), (how, None), words);
            self.wide.push(Wide { open: feed.open, ..own });
        }
        // A strip or a UPS of which nothing is certain, and only open what goes with it, is not among
        // those above. One that is a whole feed has been told with that.
        let gives = |thing: &usize| matches!(design.things[*thing].is, Is::Power(_) | Is::Strip(_));
        let is_told = |thing: &usize| {
            self.all.iter().any(|t| t.thing == *thing) || self.wide.iter().any(|w| w.things == [*thing])
        };
        let own = self.open.iter().filter(|t| gives(t) && !is_told(t));
        let own = own.map(|t| (*t, ask(&[*t])));
        let own = own.filter(|(_, (how, open))| how.is_none() && open.is_some());
        let most = own.max_by_key(|(t, (_, open))| (open.as_ref().map(|o| o.0), std::cmp::Reverse(*t)));
        if let Some((thing, answer)) = most {
            let name = design.things[thing].name.to_string();
            self.wide.push(made(name, vec![thing], answer, String::new()));
        }
    }
}

/// The devices that are cut off with what is asked about, or without internet.
fn gone_with(f: &Facts, ask: &Ask) -> Vec<usize> {
    let gone = ask.cut.iter().chain(&ask.offline).chain(&ask.strays);
    let mut gone: Vec<usize> = gone.filter_map(|t| f.at(f.design.things[*t].key.device()?)).collect();
    gone.sort_unstable();
    gone
}

/// Two things that are said one after the other.
fn and_then(first: String, then: &str) -> String {
    match (first.is_empty(), then.is_empty()) {
        (true, _) => then.to_owned(),
        (_, true) => first,
        _ if first.ends_with('.') => format!("{first} {then}"),
        _ => format!("{first}. {then}"),
    }
}

/// What goes with one thing, and what is not known of the rest.
fn words_of(f: &Facts, thing: usize) -> String {
    let design = &f.design;
    let Some(ask) = Ask::new(design, &[design.things[thing].key.clone()]) else { return String::new() };
    let open = ask.open_answer(design).map(|o| o.1);
    and_then(certain_of(f, &ask), &open.unwrap_or_default())
}

fn certain_of(f: &Facts, ask: &Ask) -> String {
    let design = &f.design;
    let how = ask.carries(design);
    let dark = match how.dark {
        0 => String::new(),
        n => plural_as(n, "device stops with it", "devices stop with it"),
    };
    if how.services == 0 {
        let gone = gone_with(f, ask);
        // Which devices are in which part says more than what they are.
        let parts = Some(ask).filter(|a| a.falls.at_once().next().is_some());
        let parts = parts.and_then(|a| a.falls.detail(|i| design.things[i].name.to_string()));
        if let Some(parts) = parts {
            let dark = if dark.is_empty() { dark } else { format!("{dark}. ") };
            return format!("{dark}In parts: {parts}.");
        }
        // All that there is needs no list.
        let lines: HashSet<usize> = f.ways.iter().flat_map(|w| w.chain.iter().copied()).collect();
        if gone.len() > 4 && gone.len() + 1 + lines.len() >= f.gear.len() {
            return "Everything else here.".into();
        }
        let gone = f.those(&gone);
        return match (dark.is_empty(), gone.is_empty()) {
            (true, _) => gone,
            (_, true) => format!("{dark}."),
            _ if how.offline > 0 => format!("{dark}. Without internet: {gone}"),
            _ => format!("{dark}. Cut off: {gone}"),
        };
    }
    // Those that most others need are named first.
    let mut lost: Vec<usize> = (0..design.things.len())
        .filter(|i| design.things[*i].is == Is::Service && !ask.is_broken(*i))
        .filter(|i| ask.end_in_use(design, *i).is_finite())
        .collect();
    lost.sort_by_key(|i| (std::cmp::Reverse(design.users(*i).len()), *i));
    let names: Vec<String> = lost.iter().map(|i| design.things[*i].name.to_string()).collect();
    let mut out = few(&names, 4);
    if !dark.is_empty() {
        out += &format!(". {}", plural_as(how.dark, "device stops too", "devices stop too"));
    }
    out
}

/// What a power cut does to what is on a battery, as far as the design says.
pub fn cut_words(f: &Facts, battery: usize) -> String {
    let design = &f.design;
    let own = &f.batteries[battery];
    // One that is only planned holds nothing yet. What goes on does so by another.
    if f.gear[own.gear].thing.is_some_and(|t| design.is_planned(t)) {
        return String::new();
    }
    let Some(ask) = Ask::new(design, &[Key::Mains]) else { return String::new() };
    let name = |g: &usize| f.gear[*g].name.clone();
    let on: Vec<usize> = own
        .feeds
        .iter()
        .map(|(g, _)| *g)
        // What is off as it is, or not there yet, does not go on.
        .filter(|g| {
            let is_on = |t| ask.end(t) > 0. && !design.is_off(t) && !design.is_planned(t);
            f.gear[*g].thing.is_some_and(is_on)
        })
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
    let dark =
        |g: &usize| f.gear[*g].thing.is_some_and(|t| ask.end_in_use(design, t) <= 0.) && !on.contains(g);
    let gone: Vec<usize> = through.into_iter().filter(dark).collect();
    // As everywhere else, by all that hangs on it.
    let said = f.gear[own.gear].thing.map(|t| (design.lasts(t), design.battery_words(t).1));
    let (lasts, why) = said.unwrap_or_default();
    let long = match lasts {
        Some(Lasts::For(m)) => format!(" for about {}", nexmap_running::lasts::long(m)),
        Some(Lasts::AtMost(m)) => format!(" for {} at most", nexmap_running::lasts::long(m)),
        _ => " for a while".into(),
    };
    let some = |all: &[usize]| list(&all.iter().map(name).collect::<Vec<_>>(), 4);
    let mut out =
        format!("In a power cut {} {} on{long}", some(&on), if on.len() == 1 { "goes" } else { "go" });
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
    match (why, lasts) {
        (Some(why), _) => out += &format!(" {why}"),
        (None, Some(Lasts::For(_))) => {}
        (None, _) => out += " How long is not known.",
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
    /// Runs, and has no way to the rest or to the internet.
    Cut,
    /// May stop or not, as something about it is not written down.
    Unknown,
    /// Was off before that, because nothing gives it power.
    Before,
}

/// The question what stops, and its answer.
#[derive(Clone, Debug)]
pub struct Stops {
    pub ask: Ask,
    /// What all that fails is called together, such as a rack or a feed.
    pub called: Option<String>,
    /// How each thing is after it.
    fates: Vec<Standing>,
}

impl Stops {
    /// `None` when none of it is there any more.
    pub fn new(f: &Facts, broken: &[Key]) -> Option<Self> {
        let design = &f.design;
        let ask = Ask::new(design, broken)?;
        let fates = (0..design.things.len()).map(|i| ask.fate(design, i)).collect();
        Some(Self { ask, called: None, fates })
    }

    pub fn state(&self, thing: usize) -> State {
        match self.fates.get(thing).copied().unwrap_or(Standing::GoesOn) {
            Standing::Asked => State::Broken,
            Standing::Planned => State::On,
            Standing::Before => State::Before,
            Standing::Stops(end) if end <= self.ask.minute => State::Off,
            Standing::Stops(end) => State::Later(end),
            _ if self.ask.is_open(thing) => State::Unknown,
            _ if [&self.ask.cut, &self.ask.offline].iter().any(|c| c.contains(&thing))
                || self.ask.cut_at(thing).is_some_and(|t| t <= self.ask.minute) =>
            {
                State::Cut
            }
            _ => State::On,
        }
    }

    /// "Without vault", and what follows from it.
    pub fn words(&self, f: &Facts) -> (String, String) {
        let design = &f.design;
        let name = |i: usize| design.things[i].name.to_string();
        let names: Vec<String> = self.ask.at.iter().map(|i| name(*i)).collect();
        let what = self.called.clone().unwrap_or_else(|| list(&names, 3));
        if let Some(why) = self.ask.off_already(design) {
            return (format!("Without {what}"), why);
        }
        // The same words as in the Plan, and what the Plan shows beside them.
        let mut parts = vec![self.ask.sentence(design)];
        parts.extend(self.ask.timing(design));
        let (now, later, on) = self.ask.count(design);
        if now + later > 0 && on > 0 {
            parts.push(format!("{} on.", plural_as(on, "service goes", "services go")));
        }
        let of_parts = self.ask.falls.detail(name);
        parts.extend(of_parts.map(|all| format!("The parts: {all}.")));
        parts.extend(self.ask.notes(design));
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
        parts.extend(self.ask.wish_words(design));
        parts.extend(self.ask.circle_words(design));
        (format!("Without {what}"), parts.join(" "))
    }
}

/// Asks about every thing, for the foot of the Sheet.
pub fn weigh(f: &Facts) -> Tolls {
    Tolls::new(f)
}
