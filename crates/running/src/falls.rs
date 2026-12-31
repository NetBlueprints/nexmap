//! Into which parts the network falls that cannot reach each other: when, which devices are in
//! each, and what of that is certain. All that shows or prints it takes it from here, and the words
//! too.

use std::fmt::Write as _;

use crate::{
    lasts::SOMETIME,
    net::{Fallen, World},
};

/// What is told of the parts, all networks together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Falls {
    /// The networks that fall apart first, each for itself, and those of which it is not known.
    pub first: Vec<Split>,
    /// Whether there are more parts later. `None` where that is not known.
    pub more: Option<bool>,
    /// Which network is the first, or whether that is at once, is not known.
    pub is_open: bool,
}

/// One network that falls into parts.
#[derive(Clone, Debug, PartialEq)]
pub struct Split {
    pub when: When,
    /// What is in each part, the largest first. `None` where it falls into parts for certain, and
    /// into which is not known.
    pub parts: Option<Vec<Vec<usize>>>,
    /// Whether more than one of them still has internet. `None` where that is not known.
    pub online: Option<bool>,
    /// What is not written down, where something of this is not known.
    pub why: Option<Open>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum When {
    AtOnce,
    /// When a battery is empty, and after how many minutes where that is known.
    Later(Option<f32>),
    /// Whether at all.
    NotKnown,
}

/// What is not written down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Open {
    /// A link that is drawn has no cable.
    Link,
    /// How much something draws.
    Load,
    /// How long a battery lasts.
    Battery,
}

impl Open {
    fn words(self) -> &'static str {
        match self {
            Self::Link => "a link has no cable",
            Self::Load => "a load is not known",
            Self::Battery => "how long a battery lasts is not known",
        }
    }
}

/// How one world goes, as far as the parts are concerned.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Course {
    /// Every moment at which something is in parts: which one it is, the minute, and the networks.
    pub moments: Vec<(usize, f32, Vec<Fallen>)>,
    pub world: World,
}

/// One network in one world: the moment, the minute, the parts, whether more than one is online,
/// and whether there are more of them later.
type Found = (usize, f32, Vec<Vec<usize>>, bool, bool);

fn found(course: &Course, net: u32) -> Option<Found> {
    let own = |all: &[Fallen]| {
        let (mut parts, mut online) = (Vec::new(), false);
        for one in all.iter().filter(|f| f.net == net) {
            parts.extend(one.parts.iter().cloned());
            online |= one.is_online;
        }
        parts.sort_by(|a: &Vec<usize>, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        (parts, online)
    };
    let mut all = course.moments.iter().map(|(n, t, all)| (*n, *t, own(all)));
    let (n, t, (parts, online)) = all.find(|m| !m.2.0.is_empty())?;
    let more = all.any(|m| m.2.0.len() > parts.len());
    Some((n, t, parts, online, more))
}

fn is_same(a: f32, b: f32) -> bool {
    a == b || (a - b).abs() < 1e-3
}

/// Whether two worlds tell the same of a network.
fn agree(a: &Option<Found>, b: &Option<Found>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            (a.0 == 0) == (b.0 == 0) && is_same(a.1, b.1) && (&a.2, a.3, a.4) == (&b.2, b.3, b.4)
        }
        _ => false,
    }
}

/// Why two worlds tell something else of a network. What they differ in is changed one by one, and
/// the first that makes a difference is a reason.
fn reason(net: u32, own: &[Option<Found>], worlds: &[Course], go: &mut dyn FnMut(World) -> Course) -> Open {
    let is_told = own.iter().all(Option::is_some);
    let parts = |f: &Option<Found>| f.as_ref().map(|f| if is_told { f.2.clone() } else { Vec::new() });
    let differs = |a: &Option<Found>, b: &Option<Found>| parts(a) != parts(b);
    // Where the parts are the same, it is the time that is not known, or what is online.
    let is_by_parts = own.iter().any(|o| differs(o, &own[0]));
    let differs =
        |a: &Option<Found>, b: &Option<Found>| if is_by_parts { differs(a, b) } else { !agree(a, b) };
    let Some(end) = (0..own.len()).find(|i| differs(&own[*i], &own[0])) else { return Open::Link };
    let mut world = worlds[0].world;
    for (at, open) in
        [Open::Link, Open::Load, Open::Battery, Open::Load, Open::Battery].into_iter().enumerate()
    {
        let next = world.like(worlds[end].world, at);
        if next == world {
            continue;
        }
        if next == worlds[end].world || differs(&found(&go(next), net), &own[0]) {
            return open;
        }
        world = next;
    }
    Open::Link
}

impl Falls {
    /// What is certain, from how it goes in each world. `go` says how it goes in another.
    pub(crate) fn new(worlds: &[Course], go: &mut dyn FnMut(World) -> Course) -> Self {
        let mut nets: Vec<u32> =
            worlds.iter().flat_map(|w| &w.moments).flat_map(|m| m.2.iter().map(|f| f.net)).collect();
        nets.sort_unstable();
        nets.dedup();
        let mut all: Vec<(Split, Option<bool>)> = Vec::new();
        let mut is_open = false;
        for net in nets {
            let own: Vec<Option<Found>> = worlds.iter().map(|w| found(w, net)).collect();
            let is_known = own.iter().all(|o| agree(o, &own[0]));
            let why = (!is_known).then(|| reason(net, &own, worlds, go));
            let Some(own) = own.into_iter().collect::<Option<Vec<Found>>>() else {
                all.push((Split { when: When::NotKnown, parts: None, online: None, why }, None));
                continue;
            };
            let Some((n, t, parts, online, more)) = own.first().cloned() else { continue };
            is_open |= own.iter().any(|f| (f.0 == 0) != (n == 0));
            let when = match n {
                0 => When::AtOnce,
                _ => When::Later((t < SOMETIME && own.iter().all(|f| is_same(f.1, t))).then_some(t)),
            };
            let is_certain = own.iter().all(|f| f.2 == parts);
            let split = Split {
                when,
                parts: is_certain.then_some(parts),
                online: own.iter().all(|f| f.3 == online).then_some(online),
                why,
            };
            all.push((split, own.iter().all(|f| f.4 == more).then_some(more)));
        }
        // The first moment is told, and that there is more. What may fall apart or not is told too.
        let known: Vec<When> = all.iter().map(|s| s.0.when).filter(|w| *w != When::NotKnown).collect();
        let first = match known.as_slice() {
            all if all.contains(&When::AtOnce) => When::AtOnce,
            [one] => *one,
            all => {
                let times = all.iter().map(|w| if let When::Later(t) = w { *t } else { None });
                let least = times.collect::<Option<Vec<f32>>>().and_then(|t| t.into_iter().reduce(f32::min));
                is_open |= !all.is_empty() && least.is_none();
                When::Later(least)
            }
        };
        let is_first = |s: &Split| match (s.when, first) {
            (When::Later(Some(a)), When::Later(Some(b))) => is_same(a, b),
            (when, first) => when == first || when == When::NotKnown,
        };
        let (told, later): (Vec<_>, Vec<_>) = all.into_iter().partition(|s| is_first(&s.0));
        let more = match told.iter().all(|s| s.1 == Some(false)) {
            _ if !later.is_empty() || told.iter().any(|s| s.1 == Some(true)) => Some(true),
            true => Some(false),
            false => None,
        };
        let mut first: Vec<Split> = told.into_iter().map(|s| s.0).collect();
        // What is certain comes first, and the larger network.
        let size = |s: &Split| s.parts.as_ref().map_or(0, |p| p.iter().map(Vec::len).sum::<usize>());
        first.sort_by_key(|s| (s.when == When::NotKnown, std::cmp::Reverse(size(s))));
        Self { first, more, is_open }
    }

    pub fn is_none(&self) -> bool {
        self.first.is_empty()
    }

    /// Puts something else for each node, such as its place on the Plan, and leaves out what has
    /// none.
    pub(crate) fn map(mut self, to: impl Fn(usize) -> Option<usize>) -> Self {
        for part in self.first.iter_mut().filter_map(|s| s.parts.as_mut()).flatten() {
            *part = part.iter().filter_map(|n| to(*n)).collect();
            part.sort_unstable();
        }
        self
    }

    /// The networks that are in parts at once and for certain.
    pub fn at_once(&self) -> impl Iterator<Item = &Split> {
        self.first.iter().filter(|s| s.when == When::AtOnce)
    }

    /// Every part that is known, with the network that it is of and its number there, from 1.
    pub fn parts(&self) -> impl Iterator<Item = (usize, usize, &[usize])> {
        let all = self.first.iter().enumerate();
        all.flat_map(|(net, s)| {
            s.parts.iter().flatten().enumerate().map(move |(i, part)| (net, i + 1, part.as_slice()))
        })
    }

    /// "floor-2, till and 10 more; floor-5 and 7 more" for what is known of the first parts.
    pub fn detail(&self, name: impl Fn(usize) -> String) -> Option<String> {
        const PARTS: usize = 4;
        const NAMES: usize = 2;
        let all: Vec<&[usize]> = self.parts().map(|p| p.2).collect();
        let part = |own: &&[usize]| {
            // One more takes no more room than to say that there is one.
            let shown = if own.len() <= NAMES + 1 { own.len() } else { NAMES };
            let mut names: Vec<String> = own[..shown].iter().map(|i| name(*i)).collect();
            if shown < own.len() {
                names.push(format!("{} more", own.len() - shown));
            }
            match names.split_last() {
                Some((last, first)) if !first.is_empty() => format!("{} and {last}", first.join(", ")),
                _ => names.concat(),
            }
        };
        let mut out: Vec<String> = all.iter().take(PARTS).map(part).collect();
        match all.len().saturating_sub(PARTS) {
            0 => {}
            1 => out.push("one more part".into()),
            n => out.push(format!("{n} more parts")),
        }
        (!out.is_empty()).then(|| out.join("; "))
    }

    /// "network in 2 parts", where there is little room.
    pub fn short(&self) -> Option<String> {
        Some(match self.first.as_slice() {
            [] => return None,
            [Split { when: When::AtOnce, parts: Some(parts), .. }] => {
                format!("network in {} parts", parts.len())
            }
            [Split { when: When::AtOnce, .. }, ..] => "network in parts".into(),
            [Split { when: When::Later(_), .. }, ..] => "network in parts later".into(),
            _ => "network in parts or not".into(),
        })
    }

    /// "The network falls into 2 parts that cannot reach each other: 12 and 8 devices."
    pub fn words(&self) -> Option<String> {
        let mut out: Vec<String> = Vec::new();
        for split in &self.first {
            out.push(split.words(out.is_empty()));
        }
        match self.more {
            _ if out.is_empty() => return None,
            Some(true) => out.push("Later more falls apart.".into()),
            _ => {}
        }
        Some(out.join(" "))
    }
}

impl Split {
    fn words(&self, is_first: bool) -> String {
        let why = || self.why.unwrap_or(Open::Link).words();
        if self.when == When::NotKnown {
            let what = if is_first { "the network" } else { "another network" };
            return format!("Whether {what} falls into parts is not known, because {}.", why());
        }
        let mut out = match (is_first, self.when) {
            (false, _) => "Another falls into".to_owned(),
            (true, When::Later(Some(t))) => {
                format!("{} the network falls into", capital(&crate::lasts::after(t)))
            }
            (true, When::Later(None)) => "Later the network falls into".into(),
            (true, _) => "The network falls into".into(),
        };
        let sizes: Option<Vec<usize>> = self.parts.as_ref().map(|all| all.iter().map(Vec::len).collect());
        if let Some(sizes) = &sizes {
            let _ = write!(out, " {}", sizes.len());
        }
        out += " parts";
        if is_first {
            out += " that cannot reach each other";
        }
        out += match self.online {
            Some(true) => ", unless over the internet",
            None => ", unless perhaps over the internet",
            Some(false) => "",
        };
        match sizes {
            Some(sizes) => {
                let _ = write!(out, ": {}.", listed(&sizes));
            }
            None => {
                let _ = write!(out, ". How large they are is not known, because {}.", why());
            }
        }
        out
    }
}

/// "12 and 8 devices", "26 devices each", or "the largest have 40, 12 and 8 devices"
fn listed(sizes: &[usize]) -> String {
    let and = |sizes: &[usize]| {
        let all: Vec<String> = sizes.iter().map(ToString::to_string).collect();
        match all.split_last() {
            Some((last, first)) if !first.is_empty() => format!("{} and {last} devices", first.join(", ")),
            _ => format!("{} devices", all.concat()),
        }
    };
    match sizes {
        [first, _, _, ..] if sizes.iter().all(|n| n == first) => format!("{first} devices each"),
        more if more.len() > 5 => format!("the largest have {}", and(&more[..3])),
        all => and(all),
    }
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fallen(net: u32, sizes: &[usize]) -> Fallen {
        let mut at = net as usize * 100;
        let part = |n: &usize| {
            at += n;
            (at - n..at).collect()
        };
        Fallen { net, parts: sizes.iter().map(part).collect(), is_online: false }
    }

    fn course(worst: bool, moments: &[(usize, f32, Vec<Fallen>)]) -> Course {
        Course { moments: moments.to_vec(), world: World::new(worst, false, false) }
    }

    fn said(worlds: &[Course]) -> String {
        // What is asked in between goes as the first one.
        Falls::new(worlds, &mut |_| worlds[0].clone()).words().unwrap_or_default()
    }

    #[test]
    fn each_network_has_a_sentence() {
        let both = vec![fallen(1, &[2, 3]), fallen(2, &[8, 12])];
        assert_eq!(
            said(&[course(false, &[(0, 0., both.clone())])]),
            "The network falls into 2 parts that cannot reach each other: 12 and 8 devices. Another falls into 2 parts: 3 and 2 devices."
        );
        assert_eq!(
            said(&[course(false, &[(1, 48., both)])]).split(" 2 ").next(),
            Some("After 48 minutes the network falls into")
        );
        let mut online = fallen(1, &[2, 2]);
        online.is_online = true;
        assert_eq!(
            said(&[course(false, &[(0, 0., vec![online])])]),
            "The network falls into 2 parts that cannot reach each other, unless over the internet: 2 and 2 devices."
        );
        assert_eq!(listed(&[9, 8, 7, 6, 5, 4]), "the largest have 9, 8 and 7 devices");
        assert_eq!(listed(&[26; 8]), "26 devices each");
    }

    #[test]
    fn more_later_is_said_after_the_first() {
        let first = (0, 0., vec![fallen(1, &[4, 3])]);
        let more = (1, 20., vec![fallen(1, &[4, 2, 2])]);
        assert!(
            said(&[course(false, &[first.clone(), more])])
                .ends_with("4 and 3 devices. Later more falls apart.")
        );
        // Falling back into fewer is nothing more.
        let same = (1, 20., vec![fallen(1, &[3, 2])]);
        assert!(!said(&[course(false, &[first.clone(), same])]).contains("Later"));
        // A second network, later than the first.
        let other = (1, 20., vec![fallen(2, &[2, 2])]);
        assert!(said(&[course(false, &[first, other])]).ends_with("Later more falls apart."));
    }

    #[test]
    fn what_is_not_known_names_its_reason() {
        let some = |sizes: &[usize]| course(false, &[(0, 0., vec![fallen(1, sizes)])]);
        let none = |world: World| Course { world, moments: Vec::new() };
        let usual = World::default();
        let because = |world: World| said(&[some(&[4, 3]), none(world)]);
        assert_eq!(
            because(World { worst: true, ..usual }),
            "Whether the network falls into parts is not known, because a link has no cable."
        );
        assert!(because(World { heavy: true, ..usual }).ends_with("because a load is not known."));
        // It holds something, and nobody knows what hangs on it.
        let short = |short: [bool; 3]| because(World { short, ..usual });
        assert!(short([false, true, false]).ends_with("because a load is not known."));
        assert!(short([true, false, false]).ends_with("because how long a battery lasts is not known."));
        let other = Course {
            world: World { worst: true, ..usual },
            moments: vec![(0, 0., vec![fallen(1, &[4, 2, 2])])],
        };
        assert_eq!(
            said(&[some(&[4, 3]), other]),
            "The network falls into parts that cannot reach each other. How large they are is not known, because a link has no cable."
        );
    }
}
