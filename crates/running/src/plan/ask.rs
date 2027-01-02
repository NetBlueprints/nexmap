//! "What stops if…?" for a plan, and how much each thing carries.

use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use nexmap_model::{DeviceType, StartOrder};
use nexmap_plan::text::plural;

use super::design::{Design, Is, Key};
use crate::{
    falls::Falls,
    lasts::{Lasts, SOMETIME, after, long},
    net::{Doubt, Planned, Root, Status, Upset},
    what_if::{Fate, Outcome, what_if},
};

/// The way out of a network, as Health has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// A line to the internet, or a cloud that stands for it.
    Out,
    Router,
    Firewall,
    LoadBalancer,
}

impl Way {
    fn of(kind: &DeviceType) -> Self {
        match kind {
            DeviceType::Router | DeviceType::SdwanEdge | DeviceType::CellularRouter => Self::Router,
            DeviceType::Firewall => Self::Firewall,
            DeviceType::LoadBalancer => Self::LoadBalancer,
            _ => Self::Out,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Out => "way out",
            Self::Router => "router",
            Self::Firewall => "firewall",
            Self::LoadBalancer => "load balancer",
        }
    }
}

/// "208 reach no router", for devices that have lost the way out, or the rest of the network.
pub fn stray_words(n: usize, way: Option<Way>) -> String {
    let (lose, reach) = if n == 1 { ("loses", "reaches") } else { ("lose", "reach") };
    match way {
        None => format!("{n} {lose} the network"),
        Some(Way::Out) => format!("{n} {lose} the way out"),
        Some(way) => format!("{n} {reach} no {}", way.name()),
    }
}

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
    /// What runs on at once and has lost its way out and to the rest.
    pub cut: Vec<usize>,
    /// What has only lost the internet at once, and still reaches the rest.
    pub offline: Vec<usize>,
    /// Devices that lose either of these later, when a battery is empty, and when.
    pub cut_later: Vec<(f32, usize)>,
    /// People who notice that before anything else, and when.
    pub cut_people: Vec<(f32, usize)>,
    /// Into which parts the network falls that cannot reach each other.
    pub falls: Falls,
    /// Devices that Health counts as lost at once besides those: where no line to the internet is
    /// drawn, they are outside the greater part of the network, or have lost its way out.
    pub strays: Vec<usize>,
    /// What each of [`Self::strays`] has lost, where that is the way out of its network: a router,
    /// for one.
    pub ways: Vec<Option<Way>>,
    /// Ways out, such as a router, that are left alone, and when. `None` where that is not known.
    /// They are still there, so they are not cut off and not counted anywhere.
    pub alone: Vec<(Option<f32>, usize)>,
    /// What goes on and is cut off, or not, with what is not written down about it.
    pub perhaps: Vec<(usize, Doubt)>,
    /// Services out on the internet, or on a cloud beside the line, that go on and that nobody here
    /// reaches any more.
    pub away: Vec<usize>,
    /// What may stop, or not, with what is not written down about it.
    pub unknown: Vec<(usize, Doubt)>,
    /// What stops when a battery is empty of which nobody knows the time does so within that many
    /// minutes.
    pub at_most: Option<f32>,
    /// What gives out because more hangs on it than it can carry.
    pub tripped: Vec<usize>,
    /// Services that go on in another place than usual, and what that is.
    pub moved: Vec<(usize, usize)>,
    /// What the answer takes for granted, a sentence each.
    pub granted: Vec<String>,
}

/// Something that is not written down, in words, and where to write it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsaid {
    pub words: String,
    pub doubt: Doubt,
    /// The thing to fill it in at.
    pub at: Option<usize>,
    /// What hangs on it.
    pub which: Vec<usize>,
}

/// Things of which something is not written down, with what that is.
pub type Open = Vec<(usize, Doubt)>;

/// How a thing is once what is asked about has failed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Standing {
    /// It is asked about itself, planned or not.
    Asked,
    /// It is not there yet, so it neither stops nor was off before.
    Planned,
    /// It was off already.
    Before,
    /// After so many minutes.
    Stops(f32),
    GoesOn,
}

/// A moment at which something stops.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    pub minute: f32,
    pub services: usize,
    pub machines: usize,
}

const NOTHING: &str = "Nothing else stops.";
const NOT_SURE: &str = "Nothing is sure to stop.";

fn nodes(design: &Design, things: &[usize]) -> HashSet<usize> {
    let mut out: HashSet<usize> = things.iter().filter_map(|i| design.node(*i)).collect();
    for thing in things.iter().filter(|i| design.things.get(**i).is_some_and(|t| t.key == Key::Internet)) {
        // The internet is gone when every line is, and what runs out there is out of reach.
        let lines = design.things.iter().enumerate().filter(|(_, t)| t.is == Is::Line);
        out.extend(lines.filter_map(|(i, _)| design.node(i)));
        // What stands for the internet has no node of its own.
        out.extend(design.node(*thing));
    }
    out
}

fn upset(design: &Design, things: &[usize]) -> Upset {
    let is_out = |i: &usize| design.things.get(*i).is_some_and(|t| t.key == Key::Internet);
    Upset { broken: nodes(design, things), no_internet: things.iter().any(is_out), ..Upset::default() }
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

/// Whether something is counted as a device that stops. The internet is none, and neither is what is
/// only planned.
fn is_device(design: &Design, thing: usize) -> bool {
    let own = &design.things[thing];
    matches!(own.is, Is::Machine(_)) && own.key != Key::Internet && !design.is_planned(thing)
}

impl Ask {
    /// Works out what stops with these things. `None` when none of them is there any more.
    pub fn new(design: &Design, broken: &[Key]) -> Option<Self> {
        let at: Vec<usize> = broken.iter().filter_map(|key| design.at(key)).collect();
        if at.is_empty() {
            return None;
        }
        let outcome = what_if(&design.net, &upset(design, &at));
        let mut ends = ends_of(design, &outcome);
        at.iter().for_each(|i| ends[*i] = 0.);
        let is_less = |i: &usize| design.node(*i).and_then(|n| outcome.fates.get(n)) == Some(&Fate::Less);
        let because = |thing: usize| match design.node(thing).and_then(|n| outcome.fates.get(n)) {
            Some(Fate::Stops { because: Some(cause), .. }) => design.thing_of(*cause),
            _ => None,
        };
        let mut ask = Self {
            broken: at.iter().map(|i| design.things[*i].key.clone()).collect(),
            less: (0..design.things.len()).filter(is_less).collect(),
            because: (0..design.things.len()).map(because).collect(),
            batteries: outcome
                .batteries
                .iter()
                .filter_map(|(node, minutes)| Some((design.thing_of(*node)?, *minutes)))
                .collect(),
            unknown: (0..design.things.len())
                .filter(|i| !at.contains(i))
                .filter_map(|i| match outcome.fates.get(design.node(i)?)? {
                    Fate::NotKnown(doubt) => Some((i, *doubt)),
                    _ => None,
                })
                .collect(),
            at_most: outcome.at_most,
            tripped: outcome.tripped.iter().filter_map(|n| design.thing_of(*n)).collect(),
            moved: outcome
                .moved
                .iter()
                .filter_map(|(n, to)| {
                    let to = match to {
                        Root::Device(machine) => design.thing_of(*machine)?,
                        Root::Outside => design.at(&Key::Internet)?,
                        _ => return None,
                    };
                    Some((design.thing_of(*n)?, to))
                })
                .filter(|(own, _)| ends[*own] > 0.)
                .collect(),
            ends,
            at,
            minute: 0.,
            cut: Vec::new(),
            offline: Vec::new(),
            cut_later: Vec::new(),
            cut_people: Vec::new(),
            falls: outcome.falls.clone().map(|n| design.thing_of(n)),
            strays: Vec::new(),
            ways: Vec::new(),
            alone: Vec::new(),
            perhaps: Vec::new(),
            away: Vec::new(),
            granted: outcome.granted.words(&design.net),
        };
        ask.add_cut(design, &outcome);
        Some(ask)
    }

    /// Fills in what goes on and is cut off, at once and as the batteries run out, and whoever
    /// notices only that.
    fn add_cut(&mut self, design: &Design, outcome: &Outcome) {
        for (node, fate) in outcome.cut.iter().enumerate() {
            let Some(thing) = design.thing_of(node).filter(|i| !self.at.contains(i)) else { continue };
            let is_person = matches!(design.things[thing].is, Is::People(_));
            // Those that stop all the same are told as that.
            let stays = !self.end(thing).is_finite();
            if !is_person && design.net.is_way_out(node) {
                match fate {
                    Fate::Stops { after, .. } if stays || *after <= 0. => {
                        self.alone.push((Some(*after), thing))
                    }
                    Fate::NotKnown(_) if stays && !self.unknown.iter().any(|u| u.0 == thing) => {
                        self.alone.push((None, thing))
                    }
                    _ => {}
                }
                continue;
            }
            match fate {
                Fate::Stops { after, .. } if is_person && *after != self.end(thing) => {
                    self.cut_people.push((*after, thing))
                }
                Fate::Stops { .. } if is_person => {}
                Fate::Stops { after, .. } if *after > 0. && stays => self.cut_later.push((*after, thing)),
                Fate::Stops { after, .. } if *after > 0. => {}
                Fate::Stops { .. } if outcome.rest.contains(&node) => self.offline.push(thing),
                Fate::Stops { .. } => self.cut.push(thing),
                Fate::NotKnown(doubt) if stays && !self.unknown.iter().any(|u| u.0 == thing) => {
                    self.perhaps.push((thing, *doubt))
                }
                _ => {}
            }
        }
        for own in [&mut self.cut, &mut self.offline] {
            own.sort_unstable();
            own.dedup();
        }
        let strays = outcome.strays.iter().filter_map(|n| design.thing_of(*n));
        self.strays = strays.filter(|i| !self.cut.contains(i) && !self.offline.contains(i)).collect();
        let way = |i: &usize| {
            let node = design.node(*i).filter(|_| outcome.is_way_out)?;
            design.net.way_out_of(node).map(Way::of)
        };
        self.ways = self.strays.iter().map(way).collect();
        for own in [&mut self.cut_later, &mut self.cut_people] {
            own.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            own.dedup();
        }
        let goes_on = |i: &usize| {
            design.things[*i].is == Is::Service && !design.is_off(*i) && !self.end(*i).is_finite()
        };
        self.away = outcome.away.iter().filter_map(|n| design.thing_of(*n)).filter(goes_on).collect();
        self.away.sort_unstable();
    }

    /// Those of [`Self::strays`] that are told by themselves. Where the network is in parts, that
    /// tells who has lost whom.
    pub fn told_strays(&self) -> &[usize] {
        if self.falls.at_once().next().is_none() { &self.strays } else { &[] }
    }

    /// The same by what they have lost, each with its own.
    pub fn strays_by_way(&self) -> Vec<(Option<Way>, Vec<usize>)> {
        let mut out: Vec<(Option<Way>, Vec<usize>)> = Vec::new();
        for (thing, way) in self.told_strays().iter().zip(&self.ways) {
            match out.iter_mut().find(|own| own.0 == *way) {
                Some(own) => own.1.push(*thing),
                None => out.push((*way, vec![*thing])),
            }
        }
        out
    }

    /// How many are lost at once: cut off, without internet, or without the way out or the rest of
    /// the network. The list, the Sheet and Health have the same number.
    pub fn lost(&self) -> usize {
        self.cut.len() + self.offline.len() + self.strays.len()
    }

    /// Whether something about it is not known: that it goes on, or that it is not cut off.
    pub fn is_open(&self, thing: usize) -> bool {
        self.unknown.iter().chain(&self.perhaps).any(|u| u.0 == thing)
    }

    /// When somebody notices by what is cut off, though they could still go on.
    pub fn cut_at(&self, person: usize) -> Option<f32> {
        self.cut_people.iter().find(|p| p.1 == person).map(|p| p.0)
    }

    /// Whether somebody cannot go on, or sits at something that is cut off.
    pub fn notices(&self, person: usize) -> bool {
        self.end(person).is_finite() || self.cut_at(person).is_some()
    }

    /// Devices that stop as well, sooner or later.
    pub fn dark(&self, design: &Design) -> usize {
        let all = design.things.iter().enumerate().filter(|(i, _)| !self.is_broken(*i));
        all.filter(|(i, _)| is_device(design, *i) && self.end(*i).is_finite()).count()
    }

    /// Everybody who notices, by how many they are.
    pub fn noticing(&self, design: &Design) -> u32 {
        let all = design.things.iter().enumerate().filter(|(i, _)| !self.is_broken(*i) && self.notices(*i));
        all.map(|(_, t)| if let Is::People(n) = t.is { n } else { 0 }).fold(0, u32::saturating_add)
    }

    /// What may stop or not, and what may be cut off or not, for all that tells or counts it. Of
    /// what is only planned that is no question yet.
    pub fn open(&self, design: &Design) -> (Open, Open) {
        let own = |all: &[(usize, Doubt)]| {
            all.iter().filter(|(i, _)| !design.is_planned(*i)).copied().collect::<Open>()
        };
        (own(&self.unknown), own(&self.perhaps))
    }

    /// The same as it is told. A strip or a UPS that may give out is told by what hangs on it, and
    /// people who may be cut off by what they sit at.
    pub fn open_things(&self, design: &Design) -> (Open, Open) {
        let is = |u: &(usize, Doubt)| &design.things[u.0].is;
        let is_told = |u: &(usize, Doubt)| !matches!(is(u), Is::Power(_) | Is::Strip(_) | Is::Host);
        let (mut stop, mut cut) = self.open(design);
        if stop.iter().any(is_told) {
            stop.retain(is_told);
        }
        cut.retain(|u| !matches!(is(u), Is::People(_)));
        (stop, cut)
    }

    /// Of how many it is not known, by the number that the answer has: "4", or "2 services and 3
    /// more", as the answer names only services where there are some.
    pub fn open_number(&self, design: &Design) -> Option<String> {
        let (stop, cut) = self.open_things(design);
        let services = self.unsure(design);
        Some(match stop.len() + cut.len() - services {
            more if services > 0 && more > 0 => format!("{} and {more} more", plural(services, "service")),
            _ => self.open_said(design)?.0.to_string(),
        })
    }

    /// Services that may stop or not.
    pub fn unsure(&self, design: &Design) -> usize {
        self.open(design).0.iter().filter(|(i, _)| design.things[*i].is == Is::Service).count()
    }

    /// The answer, wherever it is given: the worst that is true, and then what is not known.
    /// "5 services and one device stop with it, and 3 devices are cut off."
    pub fn sentence(&self, design: &Design) -> String {
        if let Some(why) = self.off_already(design) {
            return why;
        }
        let mut said = self.certain(design);
        let (open, is_place) = self.open_told(design, &said);
        let open = open.map(|o| o.1);
        if is_place {
            said = "Nothing else stops, as far as is written down.".into();
        }
        match self.falls.words() {
            Some(falls) if said == NOTHING => {
                said = format!("Nothing stops, but {}", first_lower(&falls));
            }
            falls => said.extend(falls.map(|falls| format!(" {falls}"))),
        }
        let more = [self.way_words(), self.no_line_words(design), open, design.missing()];
        let more = more.into_iter().flatten().chain(self.granted.iter().cloned());
        more.for_each(|words| said += &format!(" {words}"));
        said
    }

    /// What the answer says is not known, and of how many things.
    pub fn open_answer(&self, design: &Design) -> Option<(usize, String)> {
        self.open_told(design, &self.certain(design)).0
    }

    /// The same beside what is certain, and whether it is only that something has no place.
    fn open_told(&self, design: &Design, certain: &str) -> (Option<(usize, String)>, bool) {
        let open = self.open_said(design);
        match self.without_place(design).filter(|_| certain == NOT_SURE) {
            Some(words) => (Some((open.map_or(1, |o| o.0), words)), true),
            None => (open, false),
        }
    }

    /// "One service has no place, so nothing can be said about it.", where that is all that is not
    /// known.
    fn without_place(&self, design: &Design) -> Option<String> {
        let mut places: Vec<usize> = Vec::new();
        let (stop, cut) = self.open(design);
        for (_, doubt) in stop.iter().chain(&cut) {
            let Doubt::Place(own) = doubt else { return None };
            places.push(*own);
        }
        places.sort_unstable();
        places.dedup();
        let is_place = |i: usize| design.node(i).is_some_and(|n| places.contains(&n));
        let with = stop.iter().filter(|u| !is_place(u.0)).count();
        let (own, them) = match places.len() {
            0 => return None,
            1 => ("One service has no place".to_owned(), "it"),
            n => (format!("{n} services have no place"), "them"),
        };
        Some(match with {
            0 => format!("{own}, so nothing can be said about {them}."),
            1 => format!("{own}, so nothing can be said about {them}, nor about one more that needs {them}."),
            n => format!("{own}, so nothing can be said about {them}, nor about {n} more that need {them}."),
        })
    }

    /// Without a line on the drawing a router that fails takes nothing with it, and that says
    /// nothing of the internet.
    fn no_line_words(&self, design: &Design) -> Option<String> {
        use DeviceType::*;
        let is_way = |i: &usize| {
            let sort = design.node(*i).and_then(|n| design.net.nodes[n].sort.as_ref());
            matches!(sort, Some(Router | Firewall | SdwanEdge | CellularRouter)) && !design.is_off(*i)
        };
        let is_drawn = design.things.iter().any(|t| t.is == Is::Line);
        // What hands off to the internet is the way there by itself.
        let is_near = |i: &usize| {
            let way = design.node(*i).and_then(|n| design.net.way_out_of(n));
            matches!(way, Some(InternetGateway | Modem | Ont | SatelliteTerminal))
        };
        let what = match self.told_strays() {
            [] => "who loses the internet cannot be said",
            _ => "what that means for the internet is not known",
        };
        (!is_drawn && self.at.iter().any(|i| is_way(i) && !is_near(i)))
            .then(|| format!("No internet line is drawn, so {what}."))
    }

    /// "208 devices no longer reach a router." Whoever had a firewall and no router is told apart.
    fn way_words(&self) -> Option<String> {
        let (own, others): (Vec<_>, Vec<_>) =
            self.strays_by_way().into_iter().partition(|own| own.0.is_some_and(|way| way != Way::Out));
        let more = !self.cut.is_empty() || !self.offline.is_empty() || !others.is_empty();
        let words = own.iter().enumerate().filter_map(|(at, (way, all))| {
            let way = way.map(Way::name)?;
            Some(match (all.len(), more || at > 0) {
                (1, false) => format!("One device no longer reaches a {way}"),
                (1, true) => format!("{} more no longer reaches a {way}", if at > 0 { "one" } else { "One" }),
                (n, false) => format!("{n} devices no longer reach a {way}"),
                (n, true) => format!("{n} more no longer reach a {way}"),
            })
        });
        let mut words: Vec<String> = words.collect();
        let last = words.pop()?;
        Some(if words.is_empty() { format!("{last}.") } else { format!("{}, and {last}.", words.join(", ")) })
    }

    fn certain(&self, design: &Design) -> String {
        let (now, later, _) = self.count(design);
        let (services, dark, cut) = (now + later, self.dark(design), self.cut.len());
        let cut_later = self.cut_later.len();
        let some = |n: usize, one: &str| match n {
            0 => None,
            1 => Some(format!("one {one}")),
            n => Some(format!("{n} {one}s")),
        };
        let is = |n: usize| if n == 1 { "is" } else { "are" };
        let missing = design.missing().is_some();
        let what: Vec<String> =
            [some(services, "service"), some(dark, "device")].into_iter().flatten().collect();
        let mut parts: Vec<String> = Vec::new();
        if !what.is_empty() {
            let least = if missing { "at least " } else { "" };
            let verb = if services + dark == 1 { "stops" } else { "stop" };
            let with = if self.at.len() == 1 { "it" } else { "them" };
            parts.push(format!("{least}{} {verb} with {with}", what.join(" and ")));
        }
        let mut lost: Vec<String> = Vec::new();
        lost.extend(some(cut, "device").map(|n| format!("{n} {} cut off", is(cut))));
        let offline = self.offline.len();
        lost.extend(some(offline, "device").map(|n| {
            let n =
                if cut > 0 { n.replace(" devices", " more").replace("one device", "one more") } else { n };
            format!("{n} {} without internet", is(offline))
        }));
        // Those that have lost the router are told in a sentence of their own.
        let mut before = cut + offline;
        for (way, all) in self.strays_by_way() {
            let from = match way {
                None => "rest",
                Some(Way::Out) => "way out",
                Some(_) => continue,
            };
            let strays = all.len();
            let Some(n) = some(strays, "device") else { continue };
            let n =
                if before > 0 { n.replace(" devices", " more").replace("one device", "one more") } else { n };
            let verb = if strays == 1 { "loses" } else { "lose" };
            lost.push(format!("{n} {verb} the {from} of the network"));
            before += strays;
        }
        let nothing_yet = parts.is_empty() && lost.is_empty();
        lost.extend(some(cut_later, "device").map(|n| {
            let n = if nothing_yet {
                n
            } else {
                n.replace(" devices", " more").replace("one device", "one more")
            };
            format!("{n} {} cut off later", is(cut_later))
        }));
        if parts.is_empty() && !lost.is_empty() {
            lost[0] = format!("nothing stops, but {}", lost[0]);
        }
        parts.extend(lost);
        let people = self.noticing(design);
        if parts.is_empty() {
            let (stop, cut) = self.open(design);
            return match (people, stop.is_empty() && cut.is_empty(), missing) {
                (0, true, false) => NOTHING.into(),
                // Not that nothing stops: that is not known.
                (0, false, _) => NOT_SURE.into(),
                (0, true, true) => "Nothing else stops, as far as is written down.".into(),
                (1, ..) => "Nothing else stops, but one person notices.".into(),
                (n, ..) => format!("Nothing else stops, but {n} people notice."),
            };
        }
        let last = parts.pop().unwrap_or_default();
        let mut said = match parts.len() {
            0 => format!("{last}."),
            _ => format!("{}, and {last}.", parts.join(", ")),
        };
        said[..1].make_ascii_uppercase();
        said
    }

    /// "Of 2 services it is not known." with why, where that is one thing.
    pub fn open_words(&self, design: &Design) -> Option<String> {
        self.open_said(design).map(|(_, words)| words)
    }

    /// The same, and of how many things it is said.
    pub fn open_said(&self, design: &Design) -> Option<(usize, String)> {
        let is = |i: usize| &design.things[i].is;
        let (stop, cut) = self.open_things(design);
        let services: Vec<_> = stop.iter().filter(|u| *is(u.0) == Is::Service).copied().collect();
        let stop = if services.is_empty() { stop } else { services };
        // "More" than those that were named before.
        let (now, later, _) = self.count(design);
        let is_dark = self.dark(design) > 0;
        let is_cut = [&self.cut, &self.offline].iter().any(|all| !all.is_empty())
            || !self.cut_later.is_empty()
            || !self.told_strays().is_empty();
        let open = |own: Vec<(usize, Doubt)>, (one, many): (&str, &str), is_more: bool| {
            let more_of = |n: usize, what: &str| match is_more {
                true => format!("{n} more {what}"),
                false => format!("{n} {what}"),
            };
            let is_person = |u: &(usize, Doubt)| matches!(is(u.0), Is::People(_));
            let heads = |u: &(usize, Doubt)| if let Is::People(n) = is(u.0) { *n as usize } else { 1 };
            let mut count = own.len();
            let what = match own.as_slice() {
                [] => return None,
                [one] => design.things[one.0].name.to_string(),
                [a, b] => format!("{} and {}", design.things[a.0].name, design.things[b.0].name),
                more if *is(more[0].0) == Is::Service => more_of(more.len(), "services"),
                more if more.iter().all(is_person) => {
                    count = more.iter().map(heads).sum();
                    more_of(count, "people")
                }
                more if !more.iter().any(is_person) => more_of(more.len(), "devices"),
                more => more_of(more.len(), "devices and people"),
            };
            let verb = if own.len() == 1 { one } else { many };
            let why: Vec<String> = unsaid(design, own.iter()).into_iter().map(|u| u.words).collect();
            Some((count, format!("whether {what} {verb}"), why))
        };
        let why = |all: &[String]| match all {
            [one] => lower_first(one),
            all => format!("{} things about that are not written down.", all.len()),
        };
        let said = |what: &str, own: &[String]| {
            let mut said = format!("{what} is not known: {}", why(own));
            said[..1].make_ascii_uppercase();
            said
        };
        let is_same = |a: &[String], b: &[String]| a.len() == b.len() && a.iter().all(|w| b.contains(w));
        let goes = open(stop, ("goes on", "go on"), now + later > 0 || is_dark);
        let cut = open(cut, ("is cut off", "are cut off"), is_cut);
        match (goes, cut) {
            // What both hang on is said once.
            (Some((n, goes, a)), Some((m, cut, b))) if is_same(&a, &b) => {
                Some((n + m, said(&format!("{goes} and {cut}"), &a)))
            }
            (goes, cut) => {
                let all: Vec<_> = goes.into_iter().chain(cut).collect();
                let words: Vec<String> = all.iter().map(|(_, what, own)| said(what, own)).collect();
                (!all.is_empty()).then(|| (all.iter().map(|a| a.0).sum(), words.join(" ")))
            }
        }
    }

    /// The same in few words and by the devices, for what is said of a whole feed: "Whether NAS and 2
    /// others go on is not known: 2 things about that are not written down."
    pub fn open_briefly(&self, design: &Design) -> Option<(usize, String)> {
        let (stop, _) = self.open(design);
        let of = |is: fn(&Is) -> bool| -> Vec<(usize, Doubt)> {
            stop.iter().filter(|u| is(&design.things[u.0].is)).copied().collect()
        };
        let kinds: [fn(&Is) -> bool; 3] =
            [|is| matches!(is, Is::Machine(_)), |is| *is == Is::Service, |_| true];
        let own = kinds.into_iter().map(of).find(|own| !own.is_empty());
        let Some(own) = own else { return self.open_said(design) };
        let first = &design.things[own[0].0].name;
        let what = match own.len() - 1 {
            0 => format!("{first} goes on"),
            1 => format!("{first} and one other go on"),
            n => format!("{first} and {n} others go on"),
        };
        let why = match unsaid(design, own.iter()).as_slice() {
            [one] => lower_first(&one.words),
            all => format!("{} things about that are not written down.", all.len()),
        };
        Some((own.len(), format!("Whether {what} is not known: {why}")))
    }

    /// What is not written down and leaves part of the answer open, what the most hangs on first. It
    /// names just what the number counts.
    pub fn unsaid(&self, design: &Design) -> Vec<Unsaid> {
        let (stop, cut) = self.open_things(design);
        unsaid(design, stop.iter().chain(&cut))
    }

    /// What else there is to say, a sentence each: what moves, what nobody here reaches, what
    /// gives out, and what is only planned.
    pub fn notes(&self, design: &Design) -> Vec<String> {
        let name = |i: usize| design.things[i].name.to_string();
        let mut out = Vec::new();
        for ups in &self.tripped {
            out.push(format!("{} gives out: more hangs on it then than it can carry.", name(*ups)));
        }
        let mut to: Vec<(usize, Vec<String>)> = Vec::new();
        for (own, machine) in self.moved.iter().filter(|(i, _)| design.things[*i].is == Is::Service) {
            match to.iter_mut().find(|t| t.0 == *machine) {
                Some(all) => all.1.push(name(*own)),
                None => to.push((*machine, vec![name(*own)])),
            }
        }
        for (machine, all) in to {
            let verb = if all.len() == 1 { "moves" } else { "move" };
            out.push(format!("{} {verb} to {}.", listed(&all, 3), name(machine)));
        }
        if !self.away.is_empty() {
            let all: Vec<String> = self.away.iter().map(|i| name(*i)).collect();
            let (verb, them) = if all.len() == 1 { ("runs", "it") } else { ("run", "them") };
            out.push(format!("{} {verb}, but nobody here reaches {them}.", listed(&all, 3)));
        }
        if let Some(most) = self.at_most.filter(|_| self.ends.contains(&SOMETIME)) {
            out.push(format!("The battery is empty {} at most.", after(most)));
        }
        let planned = |i: &usize| {
            let node = design.node(*i);
            !self.is_broken(*i)
                && design.things[*i].is == Is::Service
                && self.end(*i).is_finite()
                && node.is_some_and(|n| design.net.status[n] == Status::Planned)
        };
        match (0..design.things.len()).filter(planned).count() {
            0 => {}
            1 => out.push("One service that is only planned would stop too.".into()),
            n => out.push(format!("{n} services that are only planned would stop too.")),
        }
        // That nothing hangs on what is asked about can be because of these.
        out.extend(design.net.planned.words().filter(|_| design.net.planned != Planned::All));
        // Whatever they need, nobody has said, so they are among those that go on.
        let is_bare = |i: &usize| {
            let own = &design.things[*i];
            own.is == Is::Service
                && design.says_nothing(*i)
                && !self.end(*i).is_finite()
                && !design.is_off(*i)
        };
        let unknown = |i: &usize| self.unknown.iter().any(|u| u.0 == *i);
        let (now, later, on) = self.count(design);
        if now + later > 0 && on > 0 {
            let all =
                (0..design.things.len()).filter(|i| is_bare(i) && !unknown(i) && !design.is_planned(*i));
            out.extend(match all.count() {
                0 => None,
                1 => Some("Of what goes on, one has nothing written down about what it needs.".to_owned()),
                n => Some(format!("Of what goes on, {n} have nothing written down about what they need.")),
            });
        }
        out
    }

    /// When the services stop, where that is not all at once: "3 of them stop at once, and 2 when
    /// the battery is empty."
    pub fn timing(&self, design: &Design) -> Option<String> {
        let mut when: Vec<(f32, usize)> =
            self.moments(design).iter().filter(|m| m.services > 0).map(|m| (m.minute, m.services)).collect();
        let last = when.pop()?;
        let Some(first) = when.first().copied() else {
            let one = last.1 == 1;
            let whose = if one { "The service stops" } else { "The services stop" };
            return (last.0 > 0.).then(|| format!("{whose} {}.", after(last.0)));
        };
        let between: usize = when.iter().skip(1).map(|w| w.1).sum();
        let and = if between > 0 { format!(", {between} after that") } else { String::new() };
        let first = format!("{} of the services stop {}", first.1, after(first.0));
        Some(format!("{first}{and}, and {} {}.", last.1, after(last.0)))
    }

    /// Whether it takes nothing with it, touches nobody, and nothing about that is open.
    pub fn is_nothing(&self, design: &Design) -> bool {
        let (stop, cut) = self.open(design);
        stop.is_empty()
            && cut.is_empty()
            && self.cut.is_empty()
            && self.offline.is_empty()
            && self.cut_later.is_empty()
            && self.cut_people.is_empty()
            && self.away.is_empty()
            && self.strays.is_empty()
            && self.falls.is_none()
            && self.granted.is_empty()
            && !(0..design.things.len()).any(|i| !self.is_broken(i) && self.end(i).is_finite())
    }

    /// How much hangs on what is asked about.
    pub fn carries(&self, design: &Design) -> Carries {
        let (now, later, _) = self.count(design);
        Carries {
            thing: self.at.first().copied().unwrap_or_default(),
            services: now + later,
            dark: self.dark(design),
            lost: self.lost(),
            strays: self.strays.len(),
            way: self.common_way(design),
            offline: self.offline.len(),
            people: self.noticing(design),
        }
    }

    /// What all that is lost has lost: a router, for one, or some way out where that is not the same
    /// for all of them. `None` where not all of them had one.
    fn common_way(&self, design: &Design) -> Option<Way> {
        self.strays.first()?;
        let of = |i: &usize| design.node(*i).and_then(|n| design.net.way_out_of(n)).map(Way::of);
        let mut all = self.ways.iter().copied().chain(self.cut.iter().chain(&self.offline).map(of));
        let first = all.next()??;
        all.try_fold(first, |way, own| Some(if own? == way { way } else { Way::Out }))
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

    /// The same for all that shows or counts what stops. What is only planned is not there yet, so
    /// nothing stops of it, unless it is what is asked about.
    pub fn end_in_use(&self, design: &Design, thing: usize) -> f32 {
        if design.is_planned(thing) && !self.is_broken(thing) { f32::INFINITY } else { self.end(thing) }
    }

    /// How a thing is after it, the one rule for all that draws it or reads it out.
    pub fn fate(&self, design: &Design, thing: usize) -> Standing {
        match self.end(thing) {
            _ if self.is_broken(thing) => Standing::Asked,
            _ if design.is_planned(thing) => Standing::Planned,
            _ if design.is_off(thing) => Standing::Before,
            end if end.is_finite() => Standing::Stops(end),
            _ => Standing::GoesOn,
        }
    }

    /// The moments at which something stops, the first at once.
    pub fn moments(&self, design: &Design) -> Vec<Moment> {
        let ends = (0..design.things.len()).map(|i| self.end_in_use(design, i));
        let mut times: Vec<f32> = ends.filter(|e| e.is_finite()).collect();
        times.push(0.);
        times.sort_by(f32::total_cmp);
        times.dedup();
        times
            .into_iter()
            .map(|minute| {
                let count = |want: &dyn Fn(usize) -> bool| {
                    let all = 0..design.things.len();
                    let then = |i: &usize| self.end_in_use(design, *i) == minute && !self.is_broken(*i);
                    all.filter(|i| then(i) && want(*i)).count()
                };
                Moment {
                    minute,
                    services: count(&|i| design.things[i].is == Is::Service),
                    machines: count(&|i| is_device(design, i)),
                }
            })
            .filter(|m| m.minute == 0. || m.services + m.machines > 0)
            .collect()
    }

    /// Services that stop by the minute that is shown, that stop later, and that go on. Those that
    /// are off already are none of these, and neither are those that are only planned and those of
    /// which it is not known: see [`Self::unsure`].
    pub fn count(&self, design: &Design) -> (usize, usize, usize) {
        let asked = |i: usize| self.is_broken(i) || design.is_off(i);
        let planned = |i: usize| design.is_planned(i);
        let unknown: HashSet<usize> = self.unknown.iter().map(|u| u.0).collect();
        let ends = design.things.iter().enumerate();
        let ends =
            ends.filter(|(i, t)| t.is == Is::Service && !asked(*i) && !planned(*i) && !unknown.contains(i));
        ends.fold((0, 0, 0), |(now, later, on), (i, _)| match self.end(i) {
            e if e <= self.minute => (now + 1, later, on),
            e if e.is_finite() => (now, later + 1, on),
            _ => (now, later, on + 1),
        })
    }

    /// What somebody who cannot go on misses: the needs of theirs that are not met any more. What is
    /// only planned met none of them.
    pub fn missed(&self, design: &Design, person: usize) -> Vec<usize> {
        let Some(thing) = design.things.get(person) else { return Vec::new() };
        let gone = |i: &usize| self.end(*i).is_finite() || design.is_off(*i);
        let mut out: Vec<usize> = Vec::new();
        for need in thing.needs.iter().filter(|n| !n.optional) {
            let there: Vec<usize> = need.any.iter().copied().filter(|i| !design.is_planned(*i)).collect();
            let left = there.iter().filter(|i| !gone(i)).count();
            if left < (need.least as usize).min(there.len()) {
                out.extend(there.into_iter().filter(gone));
            }
        }
        // They sit at something that stops, or are cut off from what they use.
        if out.is_empty() {
            let cause = self.because.get(person).copied().flatten();
            out.extend(cause.filter(|i| !design.is_planned(*i)));
        }
        out.dedup();
        out
    }

    /// Gear and services to start again: nothing before what it needs, then as somebody wished it,
    /// and what others wait for before the rest. Whoever shows an order takes it from here.
    pub fn back(&self, design: &Design) -> Vec<usize> {
        let depth = design.net.depth_among(|n| self.has_stopped(design, n));
        let turn = |i: usize| design.node(i).and_then(|n| depth.get(n)).copied().unwrap_or(0);
        let mut all = self.gone(design);
        let waited = self.waited_for(design, &all);
        let mut wish: Vec<u8> = (0..design.things.len()).map(|i| wish_of(design, i)).collect();
        // A machine waits for power and for the network, so where anything has to be early, all
        // machines are.
        if all.iter().any(|i| wish[*i] < NO_WISH) {
            all.iter().filter(|i| matches!(design.things[**i].is, Is::Machine(_))).for_each(|i| wish[*i] = 0);
        }
        // What something needs has to be there before it, whatever is wished for that. The earliest wish
        // goes first, all the way down and around, so that each is looked at only once.
        let (mut is_back, mut is_done) = (vec![false; wish.len()], vec![false; wish.len()]);
        all.iter().for_each(|i| is_back[*i] = true);
        let mut early = all.clone();
        early.sort_by_key(|i| wish[*i]);
        for own in early {
            let (own_wish, mut next) = (wish[own], vec![own]);
            while let Some(at) = next.pop() {
                wish[at] = wish[at].min(own_wish);
                if is_back[at] && !std::mem::replace(&mut is_done[at], true) {
                    next.extend(before(design, at));
                }
            }
        }
        all.sort_by_key(|i| (wish[*i], !waited.contains(i), turn(*i), *i));
        all
    }

    fn has_stopped(&self, design: &Design, node: usize) -> bool {
        design.thing_of(node).is_some_and(|i| self.end_in_use(design, i).is_finite())
    }

    /// What has stopped and has to be started again.
    fn gone(&self, design: &Design) -> Vec<usize> {
        (0..design.things.len())
            .filter(|i| self.end_in_use(design, *i).is_finite() && !design.is_off(*i))
            .filter(|i| matches!(design.things[*i].is, Is::Service | Is::Host | Is::Machine(_)))
            .filter(|i| design.things[*i].folded.is_none())
            .filter(|i| !matches!(design.things[*i].key, Key::Internet | Key::Nowhere))
            .collect()
    }

    /// "You said that Files can wait, but Shop is to come first and needs it. So Files is started
    /// before Shop." Where what somebody wished and what is needed say two things.
    pub fn wish_words(&self, design: &Design) -> Option<String> {
        let all = self.back(design);
        let is_back: HashSet<usize> = all.iter().copied().collect();
        let mut circle: HashMap<usize, usize> = HashMap::new();
        for (n, own) in self.circles(design).into_iter().enumerate() {
            circle.extend(own.into_iter().map(|i| (i, n)));
        }
        // Of two that need each other, none is before the other.
        let goes_round = |a: usize, b: usize| circle.get(&a).is_some_and(|n| circle.get(&b) == Some(n));
        let has_wish = |i: &&usize| design.start_order(**i).is_some();
        let mut seen: HashSet<usize> = HashSet::new();
        let mut found: Vec<(usize, usize)> = Vec::new();
        let mut early: Vec<usize> = all.iter().filter(has_wish).copied().collect();
        // Whatever was reached from an earlier one was looked at with a stricter wish.
        early.sort_by_key(|i| wish_of(design, *i));
        for own in early {
            let mut next = before(design, own);
            while let Some(at) = next.pop() {
                // What goes on is there, whatever it needs.
                if at == own || !is_back.contains(&at) || !seen.insert(at) {
                    continue;
                }
                if design.start_order(at).is_some()
                    && wish_of(design, at) > wish_of(design, own)
                    && !goes_round(at, own)
                {
                    found.push((at, own));
                }
                next.extend(before(design, at));
            }
        }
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
        out.extend(all.iter().filter(|i| design.node(**i).is_some_and(|n| design.net.is_waited_for(n))));
        out.retain(|i| all.contains(i));
        // Whoever is waited for waits for others in turn, and they are in it by the same rule.
        out
    }

    /// Services among what has stopped that need each other, so that none can be the first.
    pub fn circles(&self, design: &Design) -> Vec<Vec<usize>> {
        let all = design.net.circles_among(|n| self.has_stopped(design, n)).into_iter();
        all.map(|own| own.into_iter().filter_map(|n| design.thing_of(n)).collect::<Vec<usize>>())
            .filter(|own| own.len() > 1)
            .collect()
    }

    /// "Not in this order, as it is not known whether it stops: Shop." The services that somebody
    /// starting all of it again would miss, each by its name.
    pub fn left_words(&self, design: &Design) -> Option<String> {
        let back: HashSet<usize> = self.back(design).into_iter().collect();
        let (stop, _) = self.open(design);
        let left = stop.iter().map(|(i, _)| *i);
        let left = left.filter(|i| design.things[*i].is == Is::Service && !back.contains(i));
        let mut names: Vec<(String, usize)> = Vec::new();
        for i in left {
            let name = design.things[i].name.to_string();
            match names.iter_mut().find(|(own, _)| *own == name) {
                Some((_, n)) => *n += 1,
                None => names.push((name, 1)),
            }
        }
        let they = if names.iter().map(|(_, n)| n).sum::<usize>() == 1 { "it stops" } else { "they stop" };
        let one = |(name, n): &(String, usize)| match n {
            1 => name.clone(),
            n => format!("{n} services called {name}"),
        };
        let names: Vec<String> = names.iter().map(one).collect();
        let all = listed(&names, usize::MAX);
        (!names.is_empty()).then(|| format!("Not in this order, as it is not known whether {they}: {all}."))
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

/// How much hangs on one thing, in the one measure for all that lists what carries the most.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Carries {
    pub thing: usize,
    /// Services that stop with it, sooner or later.
    pub services: usize,
    /// Devices that stop with it.
    pub dark: usize,
    /// Devices that lose their way out or each other, counted as Health does.
    pub lost: usize,
    /// Those of [`Self::lost`] that are not cut off, and have lost the greater part of the network.
    pub strays: usize,
    /// What they have lost, where that is the way out of the network.
    pub way: Option<Way>,
    /// Those of them that have only lost the internet.
    pub offline: usize,
    /// How many people notice.
    pub people: u32,
}

impl Carries {
    pub fn is_none(&self) -> bool {
        self.services + self.dark + self.lost == 0 && self.people == 0
    }

    /// What stops the most comes first: services, then devices, then who notices.
    pub fn rank(&self) -> impl Ord + use<> {
        std::cmp::Reverse((self.services, self.dark.max(self.lost), self.people))
    }

    /// "7 stop, 8 cut off". Where no service stops, the devices that do are counted, and where
    /// nothing does, the people.
    pub fn words(&self) -> String {
        let stop = if self.services > 0 { self.services } else { self.dark };
        // Those that are cut off have no internet either.
        let lost = match (self.strays, self.offline) {
            (0, 0) => format!("{} cut off", self.lost),
            (0, _) => format!("{} without internet", self.lost),
            // Whoever is cut off has lost that as well.
            _ => stray_words(self.lost, self.way),
        };
        match (stop, self.lost) {
            (0, 0) if self.people > 0 => format!("{} notice", self.people),
            (n, 0) => format!("{n} stop"),
            (0, _) => lost,
            (n, _) => format!("{n} stop, {lost}"),
        }
    }
}

/// Each thing that is not written down once, with all that hangs on it.
fn unsaid<'a>(design: &Design, open: impl Iterator<Item = &'a (usize, Doubt)>) -> Vec<Unsaid> {
    let mut out: Vec<Unsaid> = Vec::new();
    for (thing, doubt) in open {
        match out.iter_mut().find(|u| u.doubt == *doubt) {
            Some(own) => own.which.push(*thing),
            None => out.push(design.unsaid(*doubt, *thing)),
        }
    }
    out.sort_by_key(|u| std::cmp::Reverse(u.which.len()));
    out
}

/// What something needs from among these, however many have to be there: "a or b", "a and b", and
/// "two of a, b, c".
pub fn need_words(names: &[String], least: u32) -> String {
    const WORDS: [&str; 7] = ["none", "one", "two", "three", "four", "five", "six"];
    let least = (least.max(1) as usize).min(names.len().max(1));
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [all @ .., last] if least == names.len() => format!("{} and {last}", all.join(", ")),
        all if least == 1 => all.join(" or "),
        all => {
            let count = WORDS.get(least).map_or_else(|| least.to_string(), |w| (*w).to_owned());
            format!("{count} of {}", all.join(", "))
        }
    }
}

/// Several needs in a row. Where one of them is a list itself, a stronger mark stands between.
pub fn need_list(all: &[String]) -> String {
    all.join(if all.iter().any(|n| n.contains(", ")) { "; " } else { ", " })
}

/// "A, B and C", or "A, B and 7 more"
fn listed(names: &[String], most: usize) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [all @ .., last] if names.len() <= most => format!("{} and {last}", all.join(", ")),
        all => format!("{} and {} more", all[..most - 1].join(", "), all.len() + 1 - most),
    }
}

/// For a sentence of our own that goes on another.
fn first_lower(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| c.to_lowercase().chain(chars).collect())
}

fn lower_first(text: &str) -> String {
    // A name keeps its capital, and "No cable" is none.
    let is_word = ["No ", "What ", "Nobody ", "How ", "Something "].iter().any(|w| text.starts_with(w));
    let mut chars = text.chars();
    match chars.next() {
        Some(first) if is_word => first.to_lowercase().chain(chars).collect(),
        _ => text.to_owned(),
    }
}

/// Asks about each of these things by itself, several at a time, and keeps what `take` makes of each
/// answer, in their order. `None` when `stop` says so.
pub fn ask_each<T: Send>(
    design: &Design,
    things: &[usize],
    stop: &(dyn Fn() -> bool + Sync),
    take: impl Fn(usize, &Ask) -> T + Sync,
) -> Option<Vec<(usize, T)>> {
    let next = AtomicUsize::new(0);
    let work = || {
        let mut out = Vec::new();
        while !stop()
            && let Some(at) = things.get(next.fetch_add(1, Ordering::Relaxed))
        {
            if let Some(ask) = Ask::new(design, &[design.things[*at].key.clone()]) {
                out.push((*at, take(*at, &ask)));
            }
        }
        out
    };
    // Half of what the machine has, so that whoever works meanwhile does not feel it.
    let many = std::thread::available_parallelism().map_or(1, |n| n.get() / 2).clamp(1, 6);
    let mut out = if things.len() < 200 || many == 1 {
        work()
    } else {
        std::thread::scope(|scope| {
            let all: Vec<_> = (0..many).map(|_| scope.spawn(work)).collect();
            let done = |one: std::thread::ScopedJoinHandle<'_, Vec<(usize, T)>>| {
                one.join().unwrap_or_else(|cause| std::panic::resume_unwind(cause))
            };
            all.into_iter().flat_map(done).collect()
        })
    };
    out.sort_by_key(|own: &(usize, T)| own.0);
    (!stop()).then_some(out)
}

/// How much each thing carries, worked out aside because it asks about every one of them.
#[derive(Clone, Debug, Default)]
pub struct Weights {
    /// What anything hangs on, or anybody, the most first.
    pub all: Vec<Carries>,
    /// By thing, those without which it stops.
    down: Vec<HashSet<usize>>,
    up: Vec<HashSet<usize>>,
    /// Services of which it is not known whether they go on without one device or another, and why.
    open: Open,
}

impl Weights {
    /// Asks about every thing. It gives up when `stop` says so.
    pub fn new(design: &Design, stop: &Arc<AtomicBool>) -> Option<Self> {
        Self::until(design, &|| stop.load(Ordering::Relaxed))
    }

    /// The same for whoever has another way to say that it should stop.
    pub fn until(design: &Design, stop: &(dyn Fn() -> bool + Sync)) -> Option<Self> {
        let count = design.things.len();
        let mut out = Self {
            all: Vec::with_capacity(count),
            down: vec![HashSet::new(); count],
            up: vec![HashSet::new(); count],
            open: Vec::new(),
        };
        let is_none = |at: &usize| {
            let own = &design.things[*at];
            matches!(own.is, Is::People(_)) || design.is_off(*at) || own.folded.is_some()
        };
        let things: Vec<usize> = (0..count).filter(|at| !is_none(at)).collect();
        let found = ask_each(design, &things, stop, |at, ask| {
            let with: Vec<usize> = (0..count).filter(|i| *i != at && ask.end(*i).is_finite()).collect();
            let is_service = |u: &(usize, Doubt)| design.things[u.0].is == Is::Service;
            let (mut open, _) =
                if design.things[at].key.device().is_some() { ask.open(design) } else { Default::default() };
            open.retain(is_service);
            (with, Carries { thing: at, ..ask.carries(design) }, open)
        })?;
        let mut told = HashSet::new();
        for (at, (with, own, open)) in found {
            out.open.extend(open.into_iter().filter(|u| told.insert(u.0)));
            for i in &with {
                out.down[*i].insert(at);
            }
            out.up[at].extend(with);
            if !own.is_none() {
                out.all.push(own);
            }
        }
        out.all.sort_by_key(|own| (own.rank(), own.thing));
        Some(out)
    }

    /// "Whether 4 services go on when a device fails is not known: nobody has said where DNS runs."
    pub fn open_words(&self, design: &Design) -> Option<String> {
        let what = match self.open.as_slice() {
            [] => return None,
            [one] => format!("{} goes on", design.things[one.0].name),
            all => format!("{} services go on", all.len()),
        };
        let why = match unsaid(design, self.open.iter()).as_slice() {
            [one] => lower_first(&one.words),
            all => format!("{} things about that are not written down.", all.len()),
        };
        Some(format!("Whether {what} when a device fails is not known: {why}"))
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

/// When the first battery is empty, as far as anybody can know. One of which that is not known may be
/// empty before it, and none of them is the first then.
fn first_empty(design: &Design, ask: &Ask) -> Option<String> {
    let name = |ups: &usize| design.things[*ups].name.to_string();
    type Empty<'a> = Vec<&'a (usize, f32)>;
    let (known, open): (Empty, Empty) = ask.batteries.iter().partition(|b| b.1 < SOMETIME);
    let first = known.into_iter().min_by(|a, b| a.1.total_cmp(&b.1));
    let mut said = match first {
        None if open.is_empty() => return None,
        None => Vec::new(),
        Some((_, minutes)) if open.is_empty() => {
            vec![format!("The first battery is empty after {}.", long(*minutes))]
        }
        Some((ups, minutes)) => vec![format!("{} is empty after {}.", name(ups), long(*minutes))],
    };
    let mut unknown: Vec<String> = Vec::new();
    for (ups, _) in open {
        match design.lasts(*ups) {
            Some(Lasts::AtMost(minutes)) => {
                said.push(format!("{} is empty after {} at most.", name(ups), long(minutes)))
            }
            _ => unknown.push(name(ups)),
        }
    }
    said.truncate(3);
    let is_known = !said.is_empty();
    match unknown.as_slice() {
        [] => {}
        [one] => said.push(format!("How long {one} lasts is not known.")),
        all => said.push(format!("How long {} last is not known.", listed(all, 3))),
    }
    if is_known {
        said.push("That is the time to shut things down in good order.".into());
    }
    Some(said.join(" "))
}

/// What would help, in one or two sentences. Nothing when little hangs on it.
pub fn advice(design: &Design, ask: &Ask) -> Option<String> {
    let [broken] = ask.at.as_slice() else { return None };
    let own = design.things.get(*broken)?;
    let services: Vec<usize> = (0..design.things.len())
        .filter(|i| design.things[*i].is == Is::Service && !ask.is_broken(*i))
        .filter(|i| ask.end_in_use(design, *i).is_finite())
        .collect();
    if services.len() < 2 {
        return None;
    }
    let name = &own.name;
    // Of what stops, what most of the others there need.
    let heaviest = || {
        let on = |i: &usize| design.above(*i).contains(broken);
        let lost =
            |i: usize| design.users(i).iter().filter(|u| ask.end_in_use(design, **u).is_finite()).count();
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
                matches!(t.is, Is::Machine(_)) && !design.children(*i).is_empty()
                    && ask.end_in_use(design, *i) == 0.
            });
            match bare {
                Some((_, machine)) => format!(
                    "{} is not on a battery. A UPS under it would keep what runs there going for a while.",
                    machine.name
                ),
                None => first_empty(design, ask)?,
            }
        }
        Is::Power(Some(_)) | Is::Strip(_) => {
            format!("Everything here hangs on {name}. A second supply for the busiest machine would keep it going.")
        }
        Is::Line => match design.count(|i| *i == Is::Line) {
            1 if design.net.granted().ways.is_empty() => "There is one line. A second one of another kind, such as a mobile line, would keep what needs the internet going.".into(),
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
