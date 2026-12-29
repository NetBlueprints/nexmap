//! Power: which outlet each cord takes, the load on every strip and UPS, and
//! what goes dark when a feed fails.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use nexmap_engine::fit::{Connector, Flow, connector};
use nexmap_model::{Device, Document, Id, Interface, PowerFeed, Rack};

use crate::{
    Fleet,
    gear::{
        Feed, carries_a_feed, feed_of_source, feeds_of, figure, is_pdu, is_rack_ups, is_transfer_switch,
        needs_power_cord, plural, positive, span_of,
    },
    parts::{supplies_needed, supplies_of},
};

/// Many electrical codes cap a continuous load at this share of the rating.
pub const CONTINUOUS_SHARE: f64 = 0.8;

/// "1.20 kW"
pub fn kilowatts(watts: f64) -> String {
    format!("{:.2} kW", watts / 1000.)
}

/// "58%", with halves rounded up.
pub(crate) fn percent(part: f64, whole: f64) -> String {
    format!("{}%", (part / whole * 100.).round())
}

/// A strip's capacity: amps × volts, times √3 for three-phase, which is rated
/// line to line. `None` unless both amps and volts are recorded.
pub fn strip_rating(strip: &Device) -> Option<f64> {
    let watts = positive(strip.rated_amps)? * positive(strip.rated_volts)?;
    Some(if strip.rated_phases == Some(3) { (watts * 3f64.sqrt()).round() } else { watts })
}

/// "30 A × 208 V 3-phase", or nothing without a rating.
pub fn rating_label(strip: &Device) -> String {
    let (Some(amps), Some(volts)) = (positive(strip.rated_amps), positive(strip.rated_volts)) else {
        return String::new();
    };
    format!("{amps} A × {volts} V{}", if strip.rated_phases == Some(3) { " 3-phase" } else { "" })
}

/// What a list says of a transfer switch, and of what is in it.
pub const BOTH_FEEDS: &str = "A and B";

/// One power cord, from a unit to an outlet.
#[derive(Clone, Debug, PartialEq)]
pub struct PowerCord {
    pub device: Id,
    /// The supply it goes in, for a unit that says what it is built of.
    pub supply: Option<Id>,
    pub feed: Feed,
    /// `None` when the feed has no free outlet.
    pub plug: Option<Plug>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plug {
    pub strip: Id,
    pub port: Id,
    pub outlet: String,
}

struct Outlet<'a> {
    height: f64,
    /// Decides a tie: the earlier strip, then the higher outlet.
    rank: usize,
    strip: &'a Device,
    port: usize,
}

/// Whether a port of a strip or a UPS gives power. One that says nothing does.
pub fn is_outlet(source: &Device, port: &Interface) -> bool {
    match connector(source, port) {
        Connector::Power(power) => power.flow != Some(Flow::Inlet),
        other => other == Connector::Unknown,
    }
}

/// The free outlets of one feed, found by height without scanning them all.
struct Outlets<'a> {
    /// Lowest first.
    all: Vec<Outlet<'a>>,
    /// The next free index at or above each index, and at or below. Taken
    /// entries point onward, so a run of taken outlets is crossed in one step.
    up: Vec<usize>,
    /// Shifted by one, so 0 means none.
    down: Vec<usize>,
}

const SAME: f64 = 1e-9;

fn follow(links: &mut [usize], from: usize) -> usize {
    let mut end = from;
    while links[end] != end {
        end = links[end];
    }
    let mut at = from;
    while links[at] != end {
        at = std::mem::replace(&mut links[at], end);
    }
    end
}

impl<'a> Outlets<'a> {
    fn new<'s>(strips: impl Iterator<Item = &'s &'a Device>) -> Self
    where
        'a: 's,
    {
        let mut all = Vec::new();
        for &strip in strips {
            let span = f64::from(span_of(strip));
            let top = f64::from(strip.ru.unwrap_or(1)) + span - 0.5;
            // An inlet or a network port on it is no place for a cord.
            let outlets: Vec<usize> =
                (0..strip.interfaces.len()).filter(|i| is_outlet(strip, &strip.interfaces[*i])).collect();
            let count = outlets.len() as f64;
            for (place, port) in outlets.into_iter().enumerate() {
                // Rounded, so outlets level with each other on two strips count as level.
                let height = ((top - (place as f64 + 0.5) * span / count) * 1e6).round() / 1e6;
                all.push(Outlet { height, rank: all.len(), strip, port });
            }
        }
        all.sort_by(|a, b| a.height.total_cmp(&b.height).then(a.rank.cmp(&b.rank)));
        let links = (0..=all.len()).collect::<Vec<_>>();
        Self { all, up: links.clone(), down: links }
    }

    fn take_nearest(&mut self, height: f64) -> Option<Plug> {
        let count = self.all.len();
        let above = self.all.partition_point(|o| o.height < height - SAME);
        let above = Some(follow(&mut self.up, above)).filter(|i| *i < count);
        let below = self.all.partition_point(|o| o.height < height - SAME);
        let below = follow(&mut self.down, below).checked_sub(1).map(|i| {
            // Among outlets at one height the first in rank goes first.
            let level = self.all[i].height;
            let first = self.all.partition_point(|o| o.height < level - SAME);
            follow(&mut self.up, first)
        });
        let gap = |i: usize| (self.all[i].height - height).abs();
        let best =
            match (above, below) {
                (Some(a), Some(b)) if (gap(a) - gap(b)).abs() <= SAME => {
                    if self.all[a].rank < self.all[b].rank { a } else { b }
                }
                (Some(a), Some(b)) => {
                    if gap(a) < gap(b) {
                        a
                    } else {
                        b
                    }
                }
                (a, b) => a.or(b)?,
            };
        self.up[best] = best + 1;
        self.down[best + 1] = best;
        self.plug(best)
    }

    fn plug(&self, at: usize) -> Option<Plug> {
        let Outlet { strip, port, .. } = self.all[at];
        let port = strip.interfaces.get(port)?;
        Some(Plug { strip: strip.id.clone(), port: port.id.clone(), outlet: port.name.clone() })
    }

    /// Takes the outlet that a cord is recorded in.
    fn take(&mut self, strip: &Id, port: &Id) {
        let is_it = |o: &Outlet| {
            o.strip.id == *strip && o.strip.interfaces.get(o.port).is_some_and(|p| p.id == *port)
        };
        if let Some(at) = self.all.iter().position(is_it) {
            if self.up[at] == at {
                self.up[at] = at + 1;
            }
            if self.down[at + 1] == at + 1 {
                self.down[at + 1] = at;
            }
        }
    }
}

/// Where the cords go that somebody has cabled: by the port of a supply, the strip or UPS
/// and the outlet.
pub type Leads<'a> = HashMap<(&'a Id, &'a Id), (&'a Device, &'a Id)>;

/// The recorded cords of units that say what they are built of.
pub fn leads(document: &Document) -> Leads<'_> {
    let mut out = Leads::new();
    if document.devices.iter().all(|d| d.parts.is_empty()) {
        return out;
    }
    for cable in document.rack_cables.iter() {
        for (from, to) in [(&cable.a_end, &cable.b_end), (&cable.b_end, &cable.a_end)] {
            let source = document.devices.get(to.device_id.as_str());
            if let Some(source) = source.filter(|d| d.device_type == nexmap_model::DeviceType::Ups) {
                out.insert((&from.device_id, &from.iface_id), (source, &to.iface_id));
            }
        }
    }
    out
}

/// Plugs every cord into the free outlet nearest its own height, from the top of
/// the rack down, so cords run short and level. Never doubles up an outlet. A cord that is
/// recorded goes where it is recorded.
///
/// A transfer switch is there for gear that hangs on one feed, so that takes its outlets first.
fn plan_cords(gear: &[&Device], leads: &Leads) -> Vec<PowerCord> {
    let mut strips: Vec<&Device> = gear.iter().copied().filter(|d| is_pdu(d)).collect();
    strips.sort_by(|a, b| a.ru.cmp(&b.ru).then_with(|| a.id.cmp(&b.id)));
    let (switches, strips): (Vec<&Device>, Vec<&Device>) =
        strips.into_iter().partition(|d| is_transfer_switch(d));
    let centre = |d: &Device| f64::from(d.ru.unwrap_or(1)) + f64::from(span_of(d) - 1) / 2.;
    let mut units: Vec<&Device> = gear.iter().copied().filter(|d| needs_power_cord(d)).collect();
    units.sort_by(|a, b| centre(b).total_cmp(&centre(a)).then_with(|| a.id.cmp(&b.id)));

    // The cords of each unit: one for each supply, or one for each feed it is on.
    let mut wanted: Vec<(&Device, Option<Id>, Feed, Option<Plug>)> = Vec::new();
    for unit in units {
        let supplies = supplies_of(unit);
        if supplies.is_empty() {
            wanted.extend(feeds_of(unit).iter().map(|feed| (unit, None, *feed, None)));
            continue;
        }
        for supply in supplies {
            let lead = unit.ports_of(&supply.part.id).find_map(|p| leads.get(&(&unit.id, &p.id)));
            let plug = lead.map(|(source, port)| Plug {
                strip: source.id.clone(),
                port: (*port).clone(),
                outlet: source.interface(port.as_str()).map_or(String::new(), |p| p.name.clone()),
            });
            let strip = lead.filter(|(source, _)| !is_transfer_switch(source));
            let feed = strip.map_or(supply.feed, |(source, _)| feed_of_source(source));
            wanted.push((unit, Some(supply.part.id.clone()), feed, plug));
        }
    }
    let mut switched = Outlets::new(switches.iter());
    for plug in wanted.iter().filter_map(|(.., plug)| plug.as_ref()) {
        switched.take(&plug.strip, &plug.port);
    }
    if !switches.is_empty() {
        for own in wanted.chunk_by_mut(|a, b| a.0.id == b.0.id) {
            let (unit, on) = (own[0].0, own[0].2);
            if own.iter().any(|(_, _, feed, _)| *feed != on) {
                continue;
            }
            let there =
                |plug: &Option<Plug>| plug.as_ref().is_some_and(|p| switches.iter().any(|s| s.id == p.strip));
            let has = own.iter().filter(|(.., plug)| there(plug)).count();
            let needs = supplies_needed(unit).clamp(1, own.len()).saturating_sub(has);
            for (.., plug) in own.iter_mut().filter(|(.., plug)| plug.is_none()).take(needs) {
                *plug = switched.take_nearest(centre(unit));
            }
        }
    }
    let mut cords = Vec::new();
    for feed in Feed::BOTH {
        let mut outlets = Outlets::new(strips.iter().filter(|s| feed_of_source(s) == feed));
        for plug in wanted.iter().filter_map(|(.., plug)| plug.as_ref()) {
            outlets.take(&plug.strip, &plug.port);
        }
        for (unit, supply, _, plug) in wanted.iter().filter(|(_, _, on, _)| *on == feed) {
            let mut plug = plug.clone().or_else(|| outlets.take_nearest(centre(unit)));
            if !strips.is_empty() {
                // Where its own feed has no outlet left, one of the switch is better than none.
                plug = plug.or_else(|| switched.take_nearest(centre(unit)));
            }
            cords.push(PowerCord { device: unit.id.clone(), supply: supply.clone(), feed, plug });
        }
    }
    cords
}

/// How a load compares with its rating.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadState {
    Unrated,
    Fine,
    /// Past 80% now.
    High,
    /// Past 80% when the other feed fails.
    HighOnFailure,
    /// Over its rating when the other feed fails.
    FailsOnFailure,
    /// Over its rating now.
    Over,
}

/// The load on a strip, or on all the UPS units backing a feed.
#[derive(Clone, Debug, PartialEq)]
pub struct Load {
    pub feed: Feed,
    /// In normal use: a unit's draw is shared by its live cords.
    pub normal: f64,
    /// When the other feed fails and each unit draws all its power here.
    pub failover: f64,
    pub rated: Option<f64>,
}

impl Load {
    fn new(feed: Feed, rated: Option<f64>) -> Self {
        Self { feed, normal: 0., failover: 0., rated }
    }

    fn add(&mut self, watts: f64, share: f64, on_failure: f64) {
        self.normal += watts * share;
        self.failover += watts * on_failure;
    }

    /// Whether it gives out when the other feed fails.
    pub fn gives_out(&self) -> bool {
        self.rated.is_some_and(|rated| self.failover > rated)
    }

    pub fn state(&self) -> LoadState {
        let Some(rated) = self.rated else { return LoadState::Unrated };
        if self.normal > rated {
            LoadState::Over
        } else if self.failover > rated {
            LoadState::FailsOnFailure
        } else if self.normal > rated * CONTINUOUS_SHARE {
            LoadState::High
        } else if self.failover > rated * CONTINUOUS_SHARE {
            LoadState::HighOnFailure
        } else {
            LoadState::Fine
        }
    }

    /// "1.20 kW · 58%" for a load on this source.
    pub fn describe(&self, watts: f64) -> String {
        match self.rated {
            Some(rated) => format!("{} · {}", kilowatts(watts), percent(watts, rated)),
            None => kilowatts(watts),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StripLoad {
    pub strip: Id,
    pub name: String,
    pub load: Load,
    /// "30 A × 208 V", or nothing without a rating.
    pub rating: String,
    pub outlets: usize,
    pub outlets_used: usize,
}

/// A transfer switch, which has an input on each feed.
#[derive(Clone, Debug, PartialEq)]
pub struct SwitchLoad {
    /// What is in it. Its load after a failure is that of the feed whose failure is the worse
    /// one, and it is said to be on the other.
    pub strip: StripLoad,
    /// What it carries when feed A fails, and when feed B does.
    pub when_fails: [f64; 2],
}

impl SwitchLoad {
    fn gives_out(&self, failed: Feed) -> bool {
        self.strip.load.rated.is_some_and(|rated| self.when_fails[failed as usize] > rated)
    }
}

/// The rated UPS units backing one feed. They share its load.
#[derive(Clone, Debug, PartialEq)]
pub struct UpsLoad {
    pub units: Vec<Id>,
    pub names: Vec<String>,
    pub load: Load,
}

/// One rack's power, worked out once.
///
/// A cord is live when it reaches an outlet. In a rack with no strip drawn every
/// cord counts as live, since its power is not modelled that far. A UPS backs
/// the feed it is set to and carries every live cord on it. One without an
/// output rating, or fed from both feeds, is not checked.
#[derive(Clone, Debug, PartialEq)]
pub struct RackPower {
    pub rack: Id,
    /// Feed A first, and within a feed from the top of the rack down.
    pub cords: Vec<PowerCord>,
    pub strips: Vec<StripLoad>,
    /// Transfer switches, which are on no feed alone and so are not among the strips.
    pub switches: Vec<SwitchLoad>,
    pub ups: Vec<UpsLoad>,
    by_device: HashMap<Id, Vec<usize>>,
    /// How many of its supplies each unit that has several needs.
    needs: HashMap<Id, usize>,
}

impl RackPower {
    /// `gear` is what is mounted in `rack`, as [`Fleet::gear_in`] gives it.
    pub fn new(rack: &Rack, gear: &[&Device]) -> Self {
        Self::with_leads(rack, gear, &Leads::new())
    }

    /// The same, with the cords that are recorded: see [`leads`].
    pub fn with_leads(rack: &Rack, gear: &[&Device], leads: &Leads) -> Self {
        let cords = plan_cords(gear, leads);
        let mut by_device: HashMap<Id, Vec<usize>> = HashMap::new();
        for (i, cord) in cords.iter().enumerate() {
            by_device.entry(cord.device.clone()).or_default().push(i);
        }
        let needs = gear
            .iter()
            .filter(|d| !d.parts.is_empty())
            .map(|d| (d.id.clone(), supplies_needed(d).max(1)))
            .filter(|(_, needed)| *needed > 1)
            .collect();

        let mut strips: Vec<StripLoad> = Vec::new();
        let mut switches: Vec<SwitchLoad> = Vec::new();
        let mut strip_at: HashMap<Id, (bool, usize)> = HashMap::new();
        let mut ups: BTreeMap<Feed, UpsLoad> = BTreeMap::new();
        for device in gear {
            if is_pdu(device) {
                let strip = StripLoad {
                    strip: device.id.clone(),
                    name: device.name.clone(),
                    load: Load::new(feed_of_source(device), strip_rating(device)),
                    rating: rating_label(device),
                    outlets: device.interfaces.iter().filter(|p| is_outlet(device, p)).count(),
                    outlets_used: 0,
                };
                if is_transfer_switch(device) {
                    strip_at.insert(device.id.clone(), (true, switches.len()));
                    switches.push(SwitchLoad { strip, when_fails: [0.; 2] });
                } else {
                    strip_at.insert(device.id.clone(), (false, strips.len()));
                    strips.push(strip);
                }
            } else if carries_a_feed(device)
                && device.power_feed != Some(PowerFeed::Both)
                && let Some(output) = positive(device.rated_watts)
            {
                let feed = feed_of_source(device);
                let backing = ups.entry(feed).or_insert_with(|| UpsLoad {
                    units: Vec::new(),
                    names: Vec::new(),
                    load: Load::new(feed, Some(0.)),
                });
                backing.units.push(device.id.clone());
                backing.names.push(device.name.clone());
                backing.load.rated = backing.load.rated.map(|r| r + output);
            }
        }

        let modelled = !strips.is_empty();
        for device in gear {
            let Some(mine) = by_device.get(&device.id) else { continue };
            let live: Vec<&PowerCord> =
                mine.iter().map(|&i| &cords[i]).filter(|c| !modelled || c.plug.is_some()).collect();
            let (watts, share) = (figure(device.watts), 1. / live.len().max(1) as f64);
            // Whether a cord is in a transfer switch, and the place of what it is in.
            let at = |c: &PowerCord| c.plug.as_ref().and_then(|p| strip_at.get(&p.strip)).copied();
            let switched: Vec<bool> =
                live.iter().map(|c| at(c).is_some_and(|(switched, _)| switched)).collect();
            // When one feed fails, the cords that are left share the whole draw: those on the
            // other, and those in a transfer switch.
            let left = |on: Feed| {
                let holds = live.iter().zip(&switched).filter(|(c, switched)| c.feed == on || **switched);
                1. / holds.count().max(1) as f64
            };
            for (cord, switched) in live.iter().zip(&switched) {
                match at(cord) {
                    Some((_, at)) if *switched => {
                        let switch = &mut switches[at];
                        switch.strip.load.normal += watts * share;
                        switch.strip.outlets_used += 1;
                        for failed in Feed::BOTH {
                            switch.when_fails[failed as usize] += watts * left(failed.other());
                        }
                    }
                    Some((_, at)) => {
                        strips[at].load.add(watts, share, left(cord.feed));
                        strips[at].outlets_used += 1;
                    }
                    None => {}
                }
                for on in Feed::BOTH.into_iter().filter(|on| *on == cord.feed || *switched) {
                    if let Some(backing) = ups.get_mut(&on) {
                        backing.load.add(watts, if on == cord.feed { share } else { 0. }, left(on));
                    }
                }
            }
        }
        for switch in &mut switches {
            let [a, b] = switch.when_fails;
            switch.strip.load.feed = if a > b { Feed::B } else { Feed::A };
            switch.strip.load.failover = a.max(b);
        }
        let ups = ups.into_values().collect();
        Self { rack: rack.id.clone(), cords, strips, switches, ups, by_device, needs }
    }

    pub fn cords_of(&self, device: &Id) -> impl Iterator<Item = &PowerCord> {
        self.by_device.get(device).into_iter().flatten().map(|&i| &self.cords[i])
    }

    /// What one supply gives in normal use, and when any one of the others is out. `None`
    /// for a unit whose draw is not known, and for a supply without power.
    pub fn supply_load(&self, device: &Device, supply: &Id) -> Option<(f64, f64)> {
        let watts = positive(device.watts)?;
        let live: Vec<&PowerCord> = self.cords_of(&device.id).filter(|c| self.is_live(c)).collect();
        live.iter().find(|c| c.supply.as_ref() == Some(supply))?;
        let count = live.len() as f64;
        Some((watts / count, watts / (count - 1.).max(1.)))
    }

    /// Whether a unit goes on when one of its supplies fails or its cord is pulled.
    pub fn survives_without(&self, device: &Id, supply: &Id) -> bool {
        let left = self.cords_of(device).filter(|c| self.is_live(c) && c.supply.as_ref() != Some(supply));
        left.count() >= self.needs.get(device).copied().unwrap_or(1)
    }

    /// How many units have a cord.
    pub fn powered(&self) -> usize {
        self.by_device.len()
    }

    /// The units that are dark when one feed fails, whichever it is, and those that are dark
    /// already. The score, the suggestions and the test of a feed all go by this.
    pub fn at_risk(&self) -> BTreeMap<Id, DarkReason> {
        let [mut a, b] = Feed::BOTH.map(|feed| FeedFailure::new(feed, [self]).dark);
        for (device, reason) in b {
            a.entry(device).or_insert(reason);
        }
        a
    }

    fn is_live(&self, cord: &PowerCord) -> bool {
        self.strips.is_empty() || cord.plug.is_some()
    }

    /// Whether a cord is in a transfer switch, and so on both feeds.
    pub fn is_switched(&self, cord: &PowerCord) -> bool {
        let in_it = |plug: &Plug| self.switches.iter().any(|s| s.strip.strip == plug.strip);
        cord.plug.as_ref().is_some_and(in_it)
    }

    /// The feed a cord is on, for a list: "A", or "A and B" behind a transfer switch.
    pub fn feed_label(&self, cord: &PowerCord) -> String {
        if self.is_switched(cord) { BOTH_FEEDS.into() } else { cord.feed.to_string() }
    }

    /// Every strip, and every transfer switch after them.
    pub fn strips_and_switches(&self) -> impl Iterator<Item = &StripLoad> {
        self.strips.iter().chain(self.switches.iter().map(|s| &s.strip))
    }

    /// Outlets still free on a feed.
    pub fn free_outlets(&self, feed: Feed) -> usize {
        self.strips
            .iter()
            .filter(|s| s.load.feed == feed)
            .map(|s| s.outlets.saturating_sub(s.outlets_used))
            .sum()
    }

    /// The rack's units on a feed and the outlets there for them.
    pub fn coverage(&self, feed: Feed) -> FeedCoverage {
        let strips = self.strips.iter().filter(|s| s.load.feed == feed);
        let (strips, outlets) = strips.fold((0, 0), |(n, o), s| (n + 1, o + s.outlets));
        let mut units: Vec<Id> = Vec::new();
        let mut cords = 0;
        // What is in a transfer switch asks for no outlet on a strip.
        for cord in self.cords.iter().filter(|c| c.feed == feed && !self.is_switched(c)) {
            cords += 1;
            // The cords of a unit come one after the other.
            if units.last() != Some(&cord.device) {
                units.push(cord.device.clone());
            }
        }
        FeedCoverage { feed, strips, outlets, cords, units }
    }

    /// What one unit does when `failure.failed` goes down. `None` for a unit with
    /// no power cord and for an unrated UPS.
    pub fn fate(&self, device: &Id, failure: &FeedFailure) -> Option<Fate> {
        let (failed, other) = (failure.failed, failure.failed.other());
        let overloaded: Vec<&str> = self
            .ups
            .iter()
            .filter(|u| u.load.feed == other && u.load.gives_out())
            .flat_map(|u| u.names.iter().map(String::as_str))
            .collect();
        let fail = |text: String| Some(Fate { text, loses_power: true });
        let hold = |text: String| Some(Fate { text, loses_power: false });

        if let Some(ups) = self.ups.iter().find(|u| u.units.contains(device)) {
            let Load { feed, failover, .. } = ups.load;
            let rated = ups.load.rated.unwrap_or(0.);
            if feed == failed {
                return hold("goes down with it".into());
            }
            let shared = match ups.units.len() - 1 {
                0 => String::new(),
                1 => " with 1 other UPS".into(),
                n => format!(" with {n} other UPS units"),
            };
            return if ups.load.gives_out() {
                fail(format!("overloads: {} on {}{shared}", kilowatts(failover), kilowatts(rated)))
            } else {
                hold(format!("holds {} ({}){shared}", kilowatts(failover), percent(failover, rated)))
            };
        }
        if let Some(strip) = self.strips.iter().find(|s| s.strip == *device) {
            let failover = strip.load.failover;
            if strip.load.feed == failed {
                return hold("goes down with it".into());
            }
            if !overloaded.is_empty() {
                return fail(format!("goes down: {}", overloads(&overloaded)));
            }
            return match strip.load.rated {
                None => hold(format!("carries {}; add a rating to check it", kilowatts(failover))),
                Some(rated) if failover > rated => {
                    fail(format!("trips: {} on {}", kilowatts(failover), kilowatts(rated)))
                }
                Some(rated) => hold(format!("holds {} ({})", kilowatts(failover), percent(failover, rated))),
            };
        }

        if let Some(switch) = self.switches.iter().find(|s| s.strip.strip == *device) {
            let load = switch.when_fails[failed as usize];
            if !overloaded.is_empty() {
                return fail(format!("goes down: {}", overloads(&overloaded)));
            }
            return match switch.strip.load.rated {
                None => hold(format!("goes on from feed {other} with {}", kilowatts(load))),
                Some(rated) if load > rated => {
                    fail(format!("trips: {} on {}", kilowatts(load), kilowatts(rated)))
                }
                Some(rated) => hold(format!(
                    "goes on from feed {other} with {} ({})",
                    kilowatts(load),
                    percent(load, rated)
                )),
            };
        }

        self.cords_of(device).next()?;
        let surviving = self.cords_of(device).filter(|c| c.feed == other || self.is_switched(c));
        let surviving = surviving.filter_map(|c| c.plug.as_ref()).next();
        let strip = surviving.and_then(|p| self.strips_and_switches().find(|s| s.strip == p.strip));
        let Some(reason) = failure.dark.get(device) else {
            return hold(strip.map_or("stays up".into(), |s| format!("stays up on {}", s.name)));
        };
        fail(match reason {
            DarkReason::Unpowered => "no power even now: none of its cords reaches an outlet".into(),
            DarkReason::OneFeed => format!("loses power: all its cords are on feed {failed}"),
            DarkReason::SingleCorded => format!("loses power: its only cord is on feed {failed}"),
            DarkReason::TooFewSupplies => {
                let needed = self.needs.get(device).copied().unwrap_or(1);
                format!("loses power: it needs {needed} supplies, and fewer are left on feed {other}")
            }
            DarkReason::NoStrip => format!("loses power: no PDU on feed {other}"),
            DarkReason::NoOutlet => format!("loses power: no free outlet on feed {other}"),
            DarkReason::UpsOverload => format!("loses power: {}", overloads(&overloaded)),
            DarkReason::StripTrips => {
                format!("loses power: {} trips", strip.map_or("its strip", |s| s.name.as_str()))
            }
        })
    }
}

fn overloads(names: &[&str]) -> String {
    format!("{} overload{}", names.join(" + "), if names.len() == 1 { "s" } else { "" })
}

#[derive(Clone, Debug, PartialEq)]
pub struct FeedCoverage {
    pub feed: Feed,
    pub strips: usize,
    pub outlets: usize,
    /// Every cord on this feed, also where a unit has two of them there.
    pub cords: usize,
    /// Units with a cord on this feed.
    pub units: Vec<Id>,
}

/// Why a unit has no power once a feed fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DarkReason {
    SingleCorded,
    /// It has several cords, and all of them are on the feed that fails.
    OneFeed,
    /// Some of its supplies are left, and it needs more.
    TooFewSupplies,
    NoStrip,
    NoOutlet,
    UpsOverload,
    StripTrips,
    /// It has none now either, so the failure changes nothing for it.
    Unpowered,
}

/// What one unit does when a feed fails, for its power details.
#[derive(Clone, Debug, PartialEq)]
pub struct Fate {
    pub text: String,
    pub loses_power: bool,
}

/// What happens when a feed fails.
///
/// Every cord on it dies and each unit with two cords moves its whole draw to
/// the other. What is in a transfer switch goes on from the other as well. A strip that cannot carry that trips, and a UPS that cannot takes
/// its whole feed down. Sources without a rating never give out.
#[derive(Clone, Debug, PartialEq)]
pub struct FeedFailure {
    pub failed: Feed,
    pub dark: BTreeMap<Id, DarkReason>,
    pub up: BTreeSet<Id>,
    /// Sources that go down: the failed feed's own, and strips behind an
    /// overloaded UPS.
    pub dead_sources: BTreeSet<Id>,
    /// Strips that trip, with their names.
    pub tripped: BTreeMap<Id, String>,
    /// UPS units that overload, with their names.
    pub overloaded: BTreeMap<Id, String>,
}

impl FeedFailure {
    pub fn new<'p>(failed: Feed, racks: impl IntoIterator<Item = &'p RackPower>) -> Self {
        let mut out = Self {
            failed,
            dark: BTreeMap::new(),
            up: BTreeSet::new(),
            dead_sources: BTreeSet::new(),
            tripped: BTreeMap::new(),
            overloaded: BTreeMap::new(),
        };
        for rack in racks {
            out.add(rack);
        }
        out
    }

    fn add(&mut self, power: &RackPower) {
        let failed = self.failed;
        let mut ups_down = false;
        for ups in &power.ups {
            if ups.load.feed == failed {
                self.dead_sources.extend(ups.units.iter().cloned());
            } else if ups.load.gives_out() {
                ups_down = true;
                self.overloaded.extend(ups.units.iter().cloned().zip(ups.names.iter().cloned()));
            }
        }
        for strip in &power.strips {
            if strip.load.feed == failed || ups_down {
                self.dead_sources.insert(strip.strip.clone());
            } else if strip.load.gives_out() {
                self.tripped.insert(strip.strip.clone(), strip.name.clone());
            }
        }
        for switch in &power.switches {
            let (id, name) = (&switch.strip.strip, &switch.strip.name);
            if ups_down {
                self.dead_sources.insert(id.clone());
            } else if switch.gives_out(failed) {
                self.tripped.insert(id.clone(), name.clone());
            }
        }
        let other_has_strip = power.strips.iter().any(|s| s.load.feed != failed);
        for (device, cords) in &power.by_device {
            let cords = || cords.iter().map(|i| &power.cords[*i]);
            let survivors = || cords().filter(|c| c.feed != failed || power.is_switched(c));
            let needed = power.needs.get(device).copied().unwrap_or(1);
            let trips = |c: &&PowerCord| c.plug.as_ref().is_some_and(|p| self.tripped.contains_key(&p.strip));
            let live = survivors().filter(|c| power.is_live(c));
            let holding = live.clone().filter(|c| !trips(c)).count();
            let reason = if cords().filter(|c| power.is_live(c)).count() < needed {
                Some(DarkReason::Unpowered)
            } else if survivors().next().is_none() {
                Some(if cords().count() > 1 { DarkReason::OneFeed } else { DarkReason::SingleCorded })
            } else if live.clone().next().is_some() {
                if ups_down {
                    Some(DarkReason::UpsOverload)
                } else if holding >= needed {
                    None
                } else if live.clone().any(|c| trips(&c)) {
                    Some(DarkReason::StripTrips)
                } else {
                    Some(DarkReason::TooFewSupplies)
                }
            } else if other_has_strip {
                Some(DarkReason::NoOutlet)
            } else {
                Some(DarkReason::NoStrip)
            };
            match reason {
                Some(reason) => {
                    self.dark.insert(device.clone(), reason);
                }
                None => {
                    self.up.insert(device.clone());
                }
            }
        }
    }

    /// "If feed A fails: 3 units lose power (2 single-corded, 1 on a tripped
    /// strip) · PDU 2 trips · 6 stay up"
    pub fn summary(&self) -> String {
        let mut counts: BTreeMap<DarkReason, usize> = BTreeMap::new();
        for reason in self.dark.values() {
            *counts.entry(*reason).or_default() += 1;
        }
        let unpowered = counts.remove(&DarkReason::Unpowered).unwrap_or(0);
        let lost: usize = counts.values().sum();
        let s = |n: usize| if n == 1 { "s" } else { "" };
        let up = self.up.len();

        let mut text = format!("If feed {} fails: ", self.failed);
        if lost > 0 {
            let reasons: Vec<String> = counts
                .iter()
                .map(|(reason, n)| match reason {
                    DarkReason::SingleCorded => format!("{n} single-corded"),
                    DarkReason::OneFeed => format!("{n} with all cords on feed {}", self.failed),
                    DarkReason::TooFewSupplies => format!("{n} left with too few supplies"),
                    DarkReason::NoStrip => format!("{n} no PDU on feed {}", self.failed.other()),
                    DarkReason::NoOutlet => format!("{n} no free outlet"),
                    DarkReason::UpsOverload => format!("{n} on an overloaded UPS"),
                    DarkReason::StripTrips | DarkReason::Unpowered => format!("{n} on a tripped strip"),
                })
                .collect();
            text += &format!("{} lose{} power ({})", plural(lost, "unit"), s(lost), reasons.join(", "));
        } else if up > 0 {
            text += &format!("nothing loses power ({} stay{} up)", plural(up, "unit"), s(up));
        } else {
            text += "no racked unit draws power";
        }
        for (units, verb) in [(&self.overloaded, "overload"), (&self.tripped, "trip")] {
            if !units.is_empty() {
                let names: Vec<&str> = units.values().map(String::as_str).collect();
                text += &format!(" · {} {verb}{}", names.join(", "), s(names.len()));
            }
        }
        if lost > 0 && up > 0 {
            text += &format!(" · {up} stay{} up", s(up));
        }
        if unpowered > 0 {
            let have = if unpowered == 1 { "has" } else { "have" };
            text += &format!(" · {unpowered} {have} no power even now");
        }
        text
    }
}

/// How evenly the load sits on the two feeds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FeedBalance {
    /// Watts on feeds A and B in normal use, as far as they are known.
    pub normal: [f64; 2],
}

impl FeedBalance {
    pub fn of<'a>(gear: impl IntoIterator<Item = &'a Device>) -> Self {
        let mut out = Self::default();
        for device in gear {
            if !needs_power_cord(device) {
                continue;
            }
            let (feeds, supplies) = (feeds_of(device), supplies_of(device));
            let watts = figure(device.watts);
            for supply in &supplies {
                out.normal[supply.feed as usize] += watts / supplies.len() as f64;
            }
            for feed in feeds.iter().filter(|_| supplies.is_empty()) {
                out.normal[*feed as usize] += watts / feeds.len() as f64;
            }
        }
        out
    }

    /// The gap between the feeds as a share of the whole load, from 0 to 1.
    pub fn imbalance(&self) -> f64 {
        let [a, b] = self.normal;
        if a + b > 0. { (a - b).abs() / (a + b) } else { 0. }
    }
}

/// A plan to even out a rack's feeds by moving units with one cord. It adds no
/// redundancy.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BalancePlan {
    pub moves: Vec<(Id, Feed)>,
    /// The gap between feeds in watts, before and after.
    pub gap: (f64, f64),
}

/// Moves whichever unit narrows the gap most, until none does. Never moves a
/// cord to a feed the rack does not have, that has no free outlet, or whose
/// sources it would push past 80%.
pub fn plan_balance(rack: &Rack, gear: &[&Device]) -> BalancePlan {
    let power = RackPower::new(rack, gear);
    let mut load = FeedBalance::of(gear.iter().copied()).normal;
    // What each feed carries once the other fails.
    let mut failover = Feed::BOTH.map(|feed| {
        let on_feed = gear.iter().filter(|d| needs_power_cord(d) && feeds_of(d).contains(&feed));
        on_feed.map(|d| figure(d.watts)).sum::<f64>() + 0.
    });
    let mut units: Vec<(&Device, f64, Feed)> = gear
        .iter()
        .filter(|d| needs_power_cord(d) && feeds_of(d).len() == 1)
        // A supply that names its feed is meant to be there.
        .filter(|d| supplies_of(d).iter().all(|s| s.part.feed.is_none()))
        .filter_map(|d| Some((*d, positive(d.watts)?, feeds_of(d)[0])))
        .collect();
    let modelled = !power.strips.is_empty();
    // Without a strip to go by, a feed is there if something is on it.
    let in_use = |f| gear.iter().any(|d| (needs_power_cord(d) || is_rack_ups(d)) && feeds_of(d).contains(&f));
    let mut room = Feed::BOTH.map(|f| match modelled {
        true => power.free_outlets(f),
        false if in_use(f) => usize::MAX / 2,
        false => 0,
    });
    let limit = Feed::BOTH.map(|feed| {
        let strips = power.strips.iter().filter(|s| s.load.feed == feed).map(|s| s.load.rated);
        let ups = power.ups.iter().filter(|u| u.load.feed == feed).map(|u| u.load.rated);
        strips.chain(ups).flatten().fold(f64::INFINITY, f64::min) * CONTINUOUS_SHARE
    });
    let before = (load[0] - load[1]).abs();
    // Each move narrows the gap; the limit is for figures so uneven that
    // rounding would keep it going.
    for _ in 0..units.len() * 2 {
        let from = if load[0] >= load[1] { Feed::A } else { Feed::B };
        let to = from.other();
        let gap = (load[0] - load[1]).abs();
        if room[to as usize] == 0 {
            break;
        }
        let best = units
            .iter_mut()
            .filter(|(_, watts, feed)| *feed == from && failover[to as usize] + *watts <= limit[to as usize])
            .map(|unit| ((gap - 2. * unit.1).abs(), unit))
            .reduce(|best, next| if next.0 < best.0 { next } else { best });
        let Some((_, unit)) = best.filter(|(after, _)| *after < gap - SAME) else { break };
        load[from as usize] -= unit.1;
        load[to as usize] += unit.1;
        failover[from as usize] -= unit.1;
        failover[to as usize] += unit.1;
        unit.2 = to;
        room[to as usize] -= 1;
        room[from as usize] += 1;
    }
    BalancePlan {
        moves: units
            .into_iter()
            .filter(|(d, _, feed)| feeds_of(d)[0] != *feed)
            .map(|(d, _, feed)| (d.id.clone(), feed))
            .collect(),
        gap: (before, (load[0] - load[1]).abs()),
    }
}

/// Evens out the feeds of every rack. Returns how many units changed feed.
pub fn balance_feeds(document: &mut Document) -> usize {
    let fleet = Fleet::new(document);
    let moves: Vec<_> =
        fleet.racks().iter().flat_map(|r| plan_balance(r, fleet.gear_in(r.id.as_str())).moves).collect();
    for (id, feed) in &moves {
        document.devices.update(id.as_str(), |d| d.power_feed = Some((*feed).into()));
    }
    moves.len()
}

#[cfg(test)]
mod tests {
    use nexmap_model::{
        DevicePart,
        DeviceType::*,
        PartKind,
        PowerFeed::{A, B, Both},
    };

    use super::*;
    use crate::testing::{self, rack, racked};

    fn strip(id: &str, feed: PowerFeed) -> Device {
        testing::strip(id, feed, 12, 12)
    }
    fn small_strip(id: &str, feed: PowerFeed, outlets: usize) -> Device {
        testing::strip(id, feed, outlets, 12)
    }
    fn rated(strip: Device, amps: f64, volts: f64) -> Device {
        Device { rated_amps: Some(amps), rated_volts: Some(volts), ..strip }
    }
    fn server(id: &str, ru: i32, watts: f64, feed: PowerFeed) -> Device {
        Device { watts: Some(watts), power_feed: Some(feed), ..racked(id, Server, ru, 1) }
    }
    fn ups(id: &str, feed: PowerFeed, output: f64) -> Device {
        Device { power_feed: Some(feed), rated_watts: Some(output), ..racked(id, Ups, 1, 2) }
    }
    fn power(gear: &[Device]) -> RackPower {
        RackPower::new(&rack("r1", 12), &gear.iter().collect::<Vec<_>>())
    }
    fn plugs(gear: &[Device]) -> Vec<(String, Feed, String)> {
        let outlet =
            |c: &PowerCord| c.plug.as_ref().map_or("-".into(), |p| format!("{}:{}", p.strip, p.outlet));
        power(gear).cords.iter().map(|c| (c.device.to_string(), c.feed, outlet(c))).collect()
    }
    fn fails(gear: &[Device], feed: Feed) -> FeedFailure {
        FeedFailure::new(feed, [&power(gear)])
    }
    /// As the library makes it, and as files from before have it: on one feed.
    fn switch(id: &str, outlets: usize) -> Device {
        let interfaces = (1..=outlets).map(|i| Interface::new(format!("C13-{i}"))).collect();
        Device { look: Some("transfer".into()), power_feed: Some(A), interfaces, ..racked(id, Ups, 12, 1) }
    }

    #[test]
    fn a_transfer_switch_keeps_gear_with_one_supply_on() {
        let mut gear = vec![strip("pa", A), strip("pb", B), server("s", 3, 100., A), server("t", 4, 100., B)];
        gear.push(server("u", 5, 100., Both));
        assert_eq!(dark(&fails(&gear, Feed::A)), [("s", DarkReason::SingleCorded)]);
        assert_eq!(dark(&fails(&gear, Feed::B)), [("t", DarkReason::SingleCorded)]);
        gear.push(switch("ats", 8));
        for feed in Feed::BOTH {
            let failure = fails(&gear, feed);
            assert!(failure.dark.is_empty() && !failure.dead_sources.contains("ats"), "{failure:?}");
        }
        assert_eq!(fate(&gear, "s", Feed::A).unwrap(), "stays up on ats");
        assert_eq!(fate(&gear, "ats", Feed::A).unwrap(), "goes on from feed B with 0.20 kW");
        // It is for what hangs on one feed, and the strips are for the rest.
        let power = power(&gear);
        assert_eq!((power.switches[0].strip.outlets_used, power.coverage(Feed::A).cords), (2, 1));
        assert_eq!(power.cords_of(&"s".into()).map(|c| power.feed_label(c)).collect::<Vec<_>>(), ["A and B"]);
        // With as many outlets as it has, and no more.
        gear.pop();
        gear.push(switch("ats", 1));
        assert_eq!(dark(&fails(&gear, Feed::A)).len() + dark(&fails(&gear, Feed::B)).len(), 1);
    }

    #[test]
    fn a_transfer_switch_carries_only_what_it_can() {
        let mut gear = vec![strip("pa", A), server("s", 3, 900., A), server("t", 4, 900., B)];
        gear.push(rated(switch("ats", 8), 10., 200.));
        let fine = power(&gear);
        assert_eq!((fine.switches[0].strip.load.normal, fine.switches[0].when_fails), (1800., [1800.; 2]));
        assert!(fails(&gear, Feed::A).dark.is_empty());
        gear.push(server("u", 5, 900., A));
        assert_eq!(dark(&fails(&gear, Feed::B)).len(), 3, "it trips, and with it all goes");
        // What backs the feed that is left carries all of it.
        gear.pop();
        gear.push(ups("ub", B, 2000.));
        assert_eq!(power(&gear).ups[0].load.failover, 1800.);
        assert!(fails(&gear, Feed::A).dark.is_empty());
        gear.pop();
        gear.push(ups("ub", B, 1000.));
        let failure = fails(&gear, Feed::A);
        assert_eq!(dark(&failure), [("s", DarkReason::UpsOverload), ("t", DarkReason::UpsOverload)]);
        assert!(failure.dead_sources.contains("ats") && fails(&gear, Feed::B).dark.is_empty());
    }

    #[test]
    fn a_recorded_cord_in_a_transfer_switch_is_on_both_feeds() {
        let supply =
            |id: &str| DevicePart { id: id.into(), feed: Some(B), ..DevicePart::new(PartKind::Supply) };
        let inlet = Interface { part_id: Some("psu".into()), ..Interface::new("PSU") };
        let mut document = Document::new("d");
        document.racks.insert(rack("r1", 12));
        let port = inlet.id.clone();
        let own = Device { parts: vec![supply("psu")], interfaces: vec![inlet], ..server("s", 3, 100., B) };
        let ats = switch("ats", 4);
        let outlet = ats.interfaces[2].id.clone();
        document.devices.extend([strip("pa", A), strip("pb", B), own, ats]);
        let end = |device: &str, port: &Id| nexmap_model::PortRef {
            device_id: device.into(),
            iface_id: port.clone(),
        };
        document.rack_cables.insert(nexmap_model::RackCable::new(
            end("s", &port),
            end("ats", &outlet),
            "#000",
        ));
        let gear: Vec<&Device> = document.devices.iter().collect();
        let power = RackPower::with_leads(document.racks.at(0).unwrap(), &gear, &leads(&document));
        let cord = power.cords_of(&"s".into()).next().unwrap();
        assert_eq!((cord.plug.as_ref().unwrap().outlet.as_str(), cord.feed), ("C13-3", Feed::B));
        assert!(power.at_risk().is_empty());
    }

    fn dark(failure: &FeedFailure) -> Vec<(&str, DarkReason)> {
        failure.dark.iter().map(|(id, r)| (id.as_str(), *r)).collect()
    }
    fn fate(gear: &[Device], id: &str, feed: Feed) -> Option<String> {
        let power = power(gear);
        power.fate(&id.into(), &FeedFailure::new(feed, [&power])).map(|f| f.text)
    }

    #[test]
    fn each_cord_takes_the_free_outlet_nearest_its_height() {
        let gear = [strip("pa", A), racked("top", Server, 12, 1), racked("low", Server, 2, 1)];
        assert_eq!(
            plugs(&gear),
            [("top".into(), Feed::A, "pa:C13-1".into()), ("low".into(), Feed::A, "pa:C13-11".into())]
        );
        let mut dual = server("s", 6, 0., Both);
        dual.ru_span = Some(2);
        assert_eq!(
            plugs(&[strip("pa", A), strip("pb", B), dual]),
            [("s".into(), Feed::A, "pa:C13-6".into()), ("s".into(), Feed::B, "pb:C13-6".into())]
        );
    }

    /// A server with a supply on each named feed, of so many watts each.
    fn supplied(id: &str, ru: i32, draws: f64, supplies: &[(PowerFeed, f64)]) -> Device {
        let mut device = Device { watts: Some(draws), ..racked(id, Server, ru, 1) };
        for (i, (feed, watts)) in supplies.iter().enumerate() {
            let part = nexmap_model::DevicePart {
                id: format!("{id}-s{i}").into(),
                feed: Some(feed.clone()),
                watts: Some(*watts),
                side: Some(nexmap_model::Face::Rear),
                ..nexmap_model::DevicePart::new(nexmap_model::PartKind::Supply)
            };
            device.interfaces.push(nexmap_model::Interface {
                kind: Some("C14 inlet".into()),
                part_id: Some(part.id.clone()),
                ..testing::port(&format!("{id}-p{i}"))
            });
            device.parts.push(part);
        }
        device
    }

    #[test]
    fn each_supply_has_a_cord_and_a_share_of_the_load() {
        let four = supplied("s", 6, 800., &[(A, 500.), (B, 500.), (A, 500.), (B, 500.)]);
        let all = power(&[strip("pa", A), strip("pb", B), four.clone()]);
        assert_eq!(all.cords.len(), 4);
        assert!(all.cords.iter().all(|c| c.plug.is_some() && c.supply.is_some()));
        let load = |feed| all.strips.iter().find(|s| s.load.feed == feed).unwrap().load.clone();
        assert_eq!((load(Feed::A).normal, load(Feed::A).failover), (400., 800.));
        assert_eq!(all.supply_load(&four, &"s-s0".into()), Some((200., 800. / 3.)));
        // 800 W takes two of these, so it goes on without one, and without a feed.
        assert!(all.survives_without(&"s".into(), &"s-s0".into()));
        assert!(fails(&[strip("pa", A), strip("pb", B), four.clone()], Feed::A).dark.is_empty());
        // At 1200 W it takes three, and one feed leaves two.
        let hungry = Device { watts: Some(1200.), ..four };
        let gear = [strip("pa", A), strip("pb", B), hungry];
        assert_eq!(dark(&fails(&gear, Feed::A)), [("s", DarkReason::TooFewSupplies)]);
        assert_eq!(
            fate(&gear, "s", Feed::A).as_deref(),
            Some("loses power: it needs 3 supplies, and fewer are left on feed B")
        );
        assert!(power(&gear).survives_without(&"s".into(), &"s-s1".into()));
    }

    #[test]
    fn two_supplies_on_one_feed_are_no_help_when_it_fails() {
        let gear = [strip("pa", A), strip("pb", B), supplied("s", 6, 100., &[(A, 500.), (A, 500.)])];
        assert_eq!(dark(&fails(&gear, Feed::A)), [("s", DarkReason::OneFeed)]);
        assert_eq!(fate(&gear, "s", Feed::A).as_deref(), Some("loses power: all its cords are on feed A"));
        assert_eq!(
            fails(&gear, Feed::A).summary(),
            "If feed A fails: 1 unit loses power (1 with all cords on feed A)"
        );
        assert!(fails(&gear, Feed::B).dark.is_empty());
        let none = nexmap_model::Redundancy::None;
        let mut strict = supplied("s", 6, 100., &[(A, 500.), (B, 500.)]);
        strict.redundancy = Some(none);
        let gear = [strip("pa", A), strip("pb", B), strict];
        assert_eq!(dark(&fails(&gear, Feed::B)), [("s", DarkReason::TooFewSupplies)]);
        assert!(!power(&gear).survives_without(&"s".into(), &"s-s0".into()));
    }

    #[test]
    fn a_cord_that_is_cabled_goes_where_it_is_cabled() {
        let server = supplied("s", 12, 100., &[(A, 500.), (B, 500.)]);
        let lead = testing::cable("c", ("s", "s-p0"), ("pb", "pb-o12"));
        let doc = testing::document([rack("r1", 12)], [strip("pa", A), strip("pb", B), server], [lead]);
        let fleet = Fleet::new(&doc);
        let power = RackPower::with_leads(fleet.racks()[0], fleet.gear_in("r1"), &leads(&doc));
        let where_to: Vec<_> = power
            .cords
            .iter()
            .map(|c| (c.supply.clone().unwrap().to_string(), c.feed, c.plug.clone().unwrap().outlet))
            .collect();
        assert_eq!(
            where_to,
            [("s-s0".into(), Feed::B, "C13-12".into()), ("s-s1".into(), Feed::B, "C13-1".into())],
            "both are on B now, whatever the supply says"
        );
    }

    #[test]
    fn a_full_feed_leaves_the_cord_unplugged_and_never_doubles_up() {
        let low = Device { ru: Some(4), ru_span: Some(2), ..small_strip("pa", A, 2) };
        let gear = [low, racked("a", Server, 5, 1), racked("b", Server, 5, 1), racked("c", Server, 5, 1)];
        let outlets: Vec<_> = plugs(&gear).into_iter().map(|(.., o)| o).collect();
        assert_eq!(outlets, ["pa:C13-1", "pa:C13-2", "-"]);
        assert_eq!(plugs(&[strip("pa", A), server("s", 1, 1., B)]), [("s".into(), Feed::B, "-".into())]);
    }

    #[test]
    fn the_quick_outlet_search_agrees_with_checking_every_outlet() {
        let mut dice = testing::Dice(7);
        for _ in 0..200 {
            let strips: Vec<Device> = (0..1 + dice.below(3))
                .map(|i| Device {
                    ru: Some(1 + dice.below(8) as i32),
                    ru_span: Some(1 + dice.below(12) as i32),
                    ..small_strip(&format!("p{i}"), A, 1 + dice.below(9))
                })
                .collect();
            let strips: Vec<&Device> = strips.iter().collect();
            let mut quick = Outlets::new(strips.iter());
            let mut free: Vec<(f64, usize)> = quick.all.iter().map(|o| (o.height, o.rank)).collect();
            free.sort_by_key(|(_, rank)| *rank);
            for _ in 0..free.len() + 2 {
                let aim = dice.below(40) as f64 / 2.;
                let mut best: Option<usize> = None;
                for i in 0..free.len() {
                    if best.is_none_or(|b| (free[i].0 - aim).abs() < (free[b].0 - aim).abs() - SAME) {
                        best = Some(i);
                    }
                }
                let expected = best.map(|i| free.remove(i));
                let got = quick.take_nearest(aim);
                assert_eq!(got.is_some(), expected.is_some());
                if let (Some(plug), Some((_, rank))) = (got, expected) {
                    let outlet = quick.all.iter().find(|o| o.rank == rank).unwrap();
                    assert_eq!(
                        (plug.strip, &plug.port),
                        (outlet.strip.id.clone(), &outlet.strip.interfaces[outlet.port].id)
                    );
                }
            }
        }
    }

    #[test]
    fn passive_gear_and_power_sources_have_no_cord() {
        let gear = [
            strip("pa", A),
            racked("pp", PatchPanel, 10, 1),
            racked("u", Ups, 1, 2),
            racked("srv", Server, 8, 1),
        ];
        assert_eq!(power(&gear).cords.len(), 1);
        let console = Device { watts: Some(30.), ..racked("kvm", EndUser, 5, 1) };
        assert_eq!(power(&[strip("pa", A), console]).cords.len(), 1, "a recorded draw means a cord");
    }

    #[test]
    fn a_strip_needs_amps_and_volts_to_have_a_rating() {
        let one = rated(strip("p", A), 30., 208.);
        assert_eq!(strip_rating(&one), Some(6240.));
        let three = Device { rated_phases: Some(3), ..one.clone() };
        assert_eq!(strip_rating(&three), Some(10808.));
        assert_eq!(rating_label(&three), "30 A × 208 V 3-phase");
        assert_eq!(strip_rating(&Device { rated_volts: None, ..one.clone() }), None);
        assert_eq!(strip_rating(&Device { rated_amps: Some(-3.), ..one }), None);
    }

    #[test]
    fn a_unit_with_two_cords_shares_its_draw_and_puts_it_all_on_one_when_a_feed_fails() {
        let gear = [
            rated(strip("pa", A), 16., 230.),
            strip("pb", B),
            server("s", 6, 400., Both),
            server("a", 3, 100., A),
            server("b", 2, 50., B),
        ];
        let strips = power(&gear).strips;
        assert_eq!(strips[0].load, Load { feed: Feed::A, normal: 300., failover: 500., rated: Some(3680.) });
        assert_eq!(strips[1].load, Load { feed: Feed::B, normal: 250., failover: 450., rated: None });
        // Nothing on B to plug into, so it is all on A already.
        let alone = power(&[rated(strip("pa", A), 10., 120.), server("s", 5, 2000., Both)]);
        assert_eq!(alone.strips[0].load.normal, 2000.);
        assert_eq!(alone.strips[0].load.state(), LoadState::Over);
    }

    #[test]
    fn the_80_percent_rule_applies_now_and_after_a_failure() {
        let state = |normal, failover| Load { feed: Feed::A, normal, failover, rated: Some(1000.) }.state();
        assert_eq!(state(400., 800.), LoadState::Fine);
        assert_eq!(state(400., 801.), LoadState::HighOnFailure);
        assert_eq!(state(801., 900.), LoadState::High);
        assert_eq!(state(600., 1001.), LoadState::FailsOnFailure);
        assert_eq!(state(1001., 1001.), LoadState::Over);
    }

    #[test]
    fn single_corded_gear_goes_dark_with_its_feed() {
        let gear = [
            strip("pa", A),
            strip("pb", B),
            racked("a", Server, 3, 1),
            server("ab", 5, 0., Both),
            server("b", 7, 0., B),
        ];
        let failure = fails(&gear, Feed::A);
        assert_eq!(dark(&failure), [("a", DarkReason::SingleCorded)]);
        assert_eq!(failure.up.len(), 2);
        assert_eq!(failure.dead_sources, ["pa".into()].into());
    }

    #[test]
    fn a_strip_that_cannot_carry_the_moved_load_trips_and_takes_its_gear_with_it() {
        let gear = [
            strip("pa", A),
            Device { name: "PDU B".into(), ..rated(strip("pb", B), 8., 200.) },
            server("s1", 3, 900., Both),
            server("s2", 6, 900., Both),
            server("a", 9, 100., A),
        ];
        let failure = fails(&gear, Feed::A);
        assert_eq!(failure.tripped, [("pb".into(), "PDU B".into())].into());
        assert_eq!(
            failure.summary(),
            "If feed A fails: 3 units lose power (1 single-corded, 2 on a tripped strip) · PDU B trips"
        );
        assert!(fails(&gear, Feed::B).dark.is_empty(), "a strip without a rating never trips");
        assert_eq!(fate(&gear, "s1", Feed::B).unwrap(), "stays up on pa");
        assert_eq!(fate(&gear, "s1", Feed::A).unwrap(), "loses power: PDU B trips");
        assert_eq!(fate(&gear, "a", Feed::A).unwrap(), "loses power: its only cord is on feed A");
        assert_eq!(fate(&gear, "pa", Feed::A).unwrap(), "goes down with it");
        assert_eq!(fate(&gear, "pb", Feed::A).unwrap(), "trips: 1.80 kW on 1.60 kW");
        assert_eq!(fate(&gear, "pa", Feed::B).unwrap(), "carries 1.90 kW; add a rating to check it");
        assert_eq!(fate(&gear, "missing", Feed::A), None);
    }

    #[test]
    fn a_surviving_cord_with_nowhere_to_plug_in_is_no_cord() {
        assert_eq!(
            dark(&fails(&[strip("pa", A), server("s", 3, 0., Both)], Feed::A)),
            [("s", DarkReason::NoStrip)]
        );
        let short =
            [strip("pa", A), small_strip("pb", B, 1), server("x", 9, 0., Both), server("y", 2, 0., Both)];
        assert_eq!(dark(&fails(&short, Feed::A)), [("y", DarkReason::NoOutlet)]);
    }

    #[test]
    fn a_rack_with_no_strip_drawn_is_judged_by_feed_alone() {
        let gear = [server("s", 3, 0., Both), racked("t", Server, 5, 1)];
        let failure = fails(&gear, Feed::A);
        assert_eq!(dark(&failure), [("t", DarkReason::SingleCorded)]);
        assert_eq!(fate(&gear, "s", Feed::A).unwrap(), "stays up");
        assert_eq!(
            fails(&[server("s", 1, 0., Both)], Feed::B).summary(),
            "If feed B fails: nothing loses power (1 unit stays up)"
        );
        assert_eq!(fails(&[], Feed::B).summary(), "If feed B fails: no racked unit draws power");
    }

    #[test]
    fn a_unit_without_power_now_is_not_blamed_on_the_failure() {
        let gear = [small_strip("pa", A, 1), server("x", 9, 100., A), server("y", 2, 100., A)];
        let failure = fails(&gear, Feed::B);
        assert_eq!(dark(&failure), [("y", DarkReason::Unpowered)]);
        assert_eq!(
            failure.summary(),
            "If feed B fails: nothing loses power (1 unit stays up) · 1 has no power even now"
        );
    }

    #[test]
    fn rated_ups_units_on_one_feed_share_its_load() {
        let loads = [server("s1", 5, 600., Both), server("s2", 7, 600., Both), server("a", 9, 100., A)];
        let with = |sources: &[Device]| [sources, &[strip("pa", A), strip("pb", B)], &loads].concat();
        let both = power(&with(&[ups("ua", A, 1000.), ups("ub", B, 1000.)]));
        assert_eq!(
            both.ups[0].load,
            Load { feed: Feed::A, normal: 700., failover: 1300., rated: Some(1000.) }
        );
        assert_eq!(both.ups[1].load.failover, 1200.);
        assert!(power(&with(&[ups("u", A, 0.), ups("x", Both, 3000.)])).ups.is_empty());
        let shared = with(&[ups("u1", B, 700.), ups("u2", B, 700.)]);
        assert_eq!(power(&shared).ups[0].load.rated, Some(1400.));
        assert_eq!(fate(&shared, "u1", Feed::A).unwrap(), "holds 1.20 kW (86%) with 1 other UPS");
    }

    #[test]
    fn an_overloaded_ups_takes_its_whole_feed_down() {
        let gear = [
            ups("ua", A, 1000.),
            ups("ub", B, 1000.),
            strip("pa", A),
            rated(strip("pb", B), 30., 208.),
            server("s1", 5, 600., Both),
            server("s2", 7, 600., Both),
            server("a", 9, 100., A),
        ];
        let failure = fails(&gear, Feed::A);
        assert_eq!(
            dark(&failure),
            [
                ("a", DarkReason::SingleCorded),
                ("s1", DarkReason::UpsOverload),
                ("s2", DarkReason::UpsOverload)
            ]
        );
        assert_eq!(failure.dead_sources, ["pa".into(), "pb".into(), "ua".into()].into());
        assert_eq!(
            failure.summary(),
            "If feed A fails: 3 units lose power (1 single-corded, 2 on an overloaded UPS) · ub overloads"
        );
        assert_eq!(fate(&gear, "ub", Feed::A).unwrap(), "overloads: 1.20 kW on 1.00 kW");
        assert_eq!(fate(&gear, "pb", Feed::A).unwrap(), "goes down: ub overloads");
        assert_eq!(fate(&gear, "s1", Feed::A).unwrap(), "loses power: ub overloads");
    }

    #[test]
    fn balancing_moves_single_corded_units_until_no_move_helps() {
        let plan = |gear: &[Device]| plan_balance(&rack("r1", 12), &gear.iter().collect::<Vec<_>>());
        let dual = server("d", 9, 10., Both);
        let three = [server("x", 1, 100., A), server("y", 2, 100., A), server("z", 3, 100., A), dual];
        assert!(plan(&three[..3]).moves.is_empty(), "nothing says the rack has a feed B");
        let p = plan(&three);
        assert_eq!((p.moves, p.gap), (vec![("x".into(), Feed::B)], (300., 100.)));
        assert!(plan(&[server("x", 1, 100., A), server("y", 2, 100., B)]).moves.is_empty());
        assert!(plan(&[server("d", 1, 1000., Both), server("s", 2, 50., A)]).moves.is_empty());
        assert!(plan(&[]).moves.is_empty());
    }

    #[test]
    fn balancing_never_moves_a_cord_to_a_feed_that_cannot_take_it() {
        let units = [server("x", 1, 100., A), server("y", 2, 100., A)];
        let moves = |strips: &[Device]| {
            let gear = [strips, &units].concat();
            plan_balance(&rack("r1", 12), &gear.iter().collect::<Vec<_>>()).moves.len()
        };
        assert_eq!(moves(&[strip("pa", A)]), 0, "no strip on B");
        assert_eq!(moves(&[strip("pa", A), rated(strip("pb", B), 1., 110.)]), 0, "too small a strip on B");
        assert_eq!(moves(&[strip("pa", A), strip("pb", B)]), 1);
    }

    #[test]
    fn absurd_figures_give_an_answer() {
        let mut gear = vec![rated(strip("pa", A), f64::MAX, f64::MAX), ups("u", B, f64::MAX)];
        for (i, watts) in [f64::NAN, f64::INFINITY, -1., f64::MAX, 1e-300].into_iter().enumerate() {
            gear.push(Device {
                ru: Some(i32::MAX),
                ru_span: Some(i32::MAX),
                ..server(&format!("s{i}"), 1, watts, Both)
            });
        }
        gear.push(Device { ru: Some(i32::MIN), ru_span: Some(i32::MIN), ..strip("pz", B) });
        assert!(power(&gear).strips.iter().all(|s| s.load.failover.is_finite()));
        for feed in Feed::BOTH {
            fails(&gear, feed).summary();
        }
        plan_balance(&rack("r1", 1), &gear.iter().collect::<Vec<_>>());
    }
}
