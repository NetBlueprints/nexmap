//! Power: which outlet each cord takes, the load on every strip and UPS, and
//! what goes dark when a feed fails.

use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
};

use nexmap_engine::fit::{Connector, Flow, connector, fits, fits_directly};
use nexmap_model::{Device, DeviceType, Document, Id, Interface, Lifecycle, PortRef, PowerFeed, Rack};

use crate::{
    Fleet,
    gear::{
        Feed, carries_a_feed, feed_of_source, feeds_of, figure, has_slot, is_pdu, is_rack_ups,
        is_transfer_switch, needs_power_cord, plural, positive, span_of,
    },
    parts::{supplies_needed, supplies_of},
};

/// Many electrical codes cap a continuous load at this share of the rating.
pub const CONTINUOUS_SHARE: f64 = 0.8;

/// "1.20 kW"
pub fn kilowatts(watts: f64) -> String {
    format!("{:.2} kW", watts / 1000.)
}

/// "64.5 kg", and "64 kg" where that is all: rounded the same way wherever a weight is said.
pub fn kilos(kg: f64) -> String {
    format!("{} kg", (kg * 10.).round() / 10.)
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

/// What there is to say of the inputs of a transfer switch: the feeds that it has, and those on
/// which it waits for an outlet.
pub fn inputs_words(on: Reach, waits: &[Feed]) -> String {
    let has = |feed: Feed| {
        let (feed, other) = (feed, feed.other());
        let to_do = match waits.contains(&other) {
            true => format!("No free outlet is left on feed {other}, so"),
            false => format!("Plug the other one into feed {other}, or"),
        };
        format!("Only an input on feed {feed} has power. {to_do} what is in it goes dark with feed {feed}.")
    };
    match (on, waits) {
        ([true, false], _) => has(Feed::A),
        ([false, true], _) => has(Feed::B),
        ([true, true], _) => {
            "It has an input on feed A and one on feed B. What is in it stays on when one of them fails."
                .into()
        }
        (_, []) => {
            "It takes an input on feed A and one on feed B. Nothing in this rack gives it power yet.".into()
        }
        (_, [one]) => format!("It has no power: no free outlet is left on feed {one}."),
        _ => "It has no power: no free outlet is left on feed A, nor on feed B.".into(),
    }
}

/// One power cord, from a unit to an outlet.
#[derive(Clone, Debug, PartialEq)]
pub struct PowerCord {
    pub device: Id,
    /// The supply it goes in, for a unit that says what it is built of.
    pub supply: Option<Id>,
    pub feed: Feed,
    /// `None` when the feed has no free outlet.
    pub plug: Option<Plug>,
    /// Whether somebody has drawn it. The others are where the plan has them.
    pub drawn: bool,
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

/// Whether the cord that comes with the gear goes in. A large outlet feeds a small inlet too, with
/// another cord, and is better left to what needs it.
fn is_alike(outlet: Connector, inlet: Connector) -> bool {
    let other_size = match (outlet, inlet) {
        (Connector::Power(a), Connector::Power(b)) => a.size.zip(b.size).is_some_and(|(a, b)| a != b),
        _ => false,
    };
    !other_size && fits_directly(outlet, inlet)
}

fn goes_in(outlet: &Outlet, takes: Connector, fits: fn(Connector, Connector) -> bool) -> bool {
    fits(connector(outlet.strip, &outlet.strip.interfaces[outlet.port]), takes)
}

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

    /// The free outlet nearest to a height. One for the cord of the gear comes before one that takes
    /// another cord, and that before one it does not go in at all.
    fn take_nearest(&mut self, height: f64, takes: Connector) -> Option<Plug> {
        let nearest = self.nearest(height)?;
        let at = if goes_in(&self.all[nearest], takes, is_alike) {
            nearest
        } else {
            self.nearest_fit(height, takes, |_| true)?
        };
        self.take_at(at)
    }

    /// The free outlet of one source nearest to a height.
    fn take_on(&mut self, source: &Id, height: f64, takes: Connector) -> Option<Plug> {
        self.take_at(self.nearest_fit(height, takes, |o| o.strip.id == *source)?)
    }

    /// The free outlet nearest to a height that is on one of some sources.
    fn take_among(&mut self, sources: &BTreeSet<Id>, height: f64, takes: Connector) -> Option<Plug> {
        self.take_at(self.nearest_fit(height, takes, |o| sources.contains(&o.strip.id))?)
    }

    fn nearest_fit(&self, height: f64, takes: Connector, is_one: impl Fn(&Outlet) -> bool) -> Option<usize> {
        let that = |fit| self.nearest_that(height, |o| is_one(o) && goes_in(o, takes, fit));
        that(is_alike)
            .or_else(|| that(fits_directly))
            .or_else(|| that(fits))
            .or_else(|| self.nearest_that(height, &is_one))
    }

    /// The same as [`Self::nearest`] among some of them, by looking at each.
    fn nearest_that(&self, height: f64, is_one: impl Fn(&Outlet) -> bool) -> Option<usize> {
        let gap = |i: usize| ((self.all[i].height - height).abs() * 1e6).round();
        (0..self.all.len())
            .filter(|i| self.up[*i] == *i && is_one(&self.all[*i]))
            .min_by(|a, b| gap(*a).total_cmp(&gap(*b)).then(self.all[*a].rank.cmp(&self.all[*b].rank)))
    }

    fn nearest(&mut self, height: f64) -> Option<usize> {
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
        Some(best)
    }

    fn take_at(&mut self, at: usize) -> Option<Plug> {
        self.up[at] = at + 1;
        self.down[at + 1] = at;
        self.plug(at)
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

/// The free outlet nearest to a unit that its cord goes in, on one of some strips or UPS units.
pub fn nearest_outlet(
    sources: &[&Device],
    unit: &Device,
    used: &HashSet<PortRef>,
    takes: Connector,
) -> Option<PortRef> {
    let mut outlets = Outlets::new(sources.iter());
    used.iter().for_each(|at| outlets.take(&at.device_id, &at.iface_id));
    let that = |fit| outlets.nearest_that(centre(unit), |o| goes_in(o, takes, fit));
    let at = that(is_alike).or_else(|| that(fits_directly)).or_else(|| that(fits))?;
    outlets.plug(at).map(|plug| PortRef { device_id: plug.strip, iface_id: plug.port })
}

/// The middle of a unit, in units from the floor.
fn centre(device: &Device) -> f64 {
    f64::from(device.ru.unwrap_or(1)) + f64::from(span_of(device) - 1) / 2.
}

/// Which feeds keep a source on: A, and B.
pub type Reach = [bool; 2];

/// What a strip, a UPS or a transfer switch is itself plugged into: the sources and the outlets.
type Inputs<'a> = HashMap<&'a Id, Vec<(&'a Device, &'a Id)>>;

/// Where the cords go that somebody has cabled, and what the sources of a design hang on.
#[derive(Default)]
pub struct Leads<'a> {
    /// By the port of a supply, the strip or UPS and the outlet.
    cords: HashMap<(&'a Id, &'a Id), (&'a Device, &'a Id)>,
    inputs: Inputs<'a>,
    /// The feeds of every source in the design.
    reach: HashMap<&'a Id, Reach>,
    /// Feeds on which an input of a transfer switch, that nobody has drawn, finds no outlet.
    short: BTreeSet<(Id, Feed)>,
}

impl<'a> Leads<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    /// What a port of a unit is plugged into, and the outlet there.
    pub fn get(&self, device: &'a Id, port: &'a Id) -> Option<(&'a Device, &'a Id)> {
        self.cords.get(&(device, port)).copied()
    }

    /// What a supply is plugged into, if somebody has cabled it.
    fn in_supply(&self, device: &Device, part: &Id) -> Option<(&'a Device, &'a Id)> {
        device.ports_of(part).find_map(|p| self.cords.get(&(&device.id, &p.id))).copied()
    }

    /// The feeds that a strip, a UPS or a transfer switch has.
    pub fn feeds_on(&self, source: &Id) -> [bool; 2] {
        self.reach.get(source).copied().unwrap_or_default()
    }

    /// What a source is plugged into, as far as somebody has cabled it.
    pub fn inputs_of(&self, source: &Id) -> &[(&'a Device, &'a Id)] {
        self.inputs.get(source).map_or(&[], Vec::as_slice)
    }
}

/// The recorded cords of a design.
pub fn leads(document: &Document) -> Leads<'_> {
    let is_source = |d: &&Device| d.device_type == DeviceType::Ups;
    let mut out = Leads::default();
    for cable in document.rack_cables.iter() {
        for (from, to) in [(&cable.a_end, &cable.b_end), (&cable.b_end, &cable.a_end)] {
            let Some(source) = document.devices.get(to.device_id.as_str()).filter(is_source) else {
                continue;
            };
            out.cords.insert((&from.device_id, &from.iface_id), (source, &to.iface_id));
            // From one source to another it goes from an outlet to an inlet.
            let taker = document.devices.get(from.device_id.as_str()).filter(is_source);
            let is = |d: &Device, port: &Id| d.interface(port.as_str()).map(|p| is_outlet(d, p));
            if let Some(taker) = taker
                && taker.id != source.id
                && is(source, &to.iface_id) == Some(true)
                && is(taker, &from.iface_id) == Some(false)
            {
                out.inputs.entry(&taker.id).or_default().push((source, &to.iface_id));
            }
        }
    }
    let sources: Vec<&Device> = document.devices.iter().filter(is_source).collect();
    out.reach = reaches(&sources, &out.inputs, &out.short);
    let loose = |d: &&&Device| is_transfer_switch(d) && !out.inputs.contains_key(&d.id);
    let racks: BTreeSet<&Id> = sources.iter().filter(loose).filter_map(|d| d.rack_id.as_ref()).collect();
    if !racks.is_empty() {
        let fleet = Fleet::new(document);
        let gear: Vec<&[&Device]> = racks.iter().map(|rack| fleet.gear_in(rack.as_str())).collect();
        settle(&sources, &gear, &mut out);
    }
    out
}

/// Takes the feeds off transfer switches on which the plan has no outlet left for their input. What
/// was planned in such a switch goes elsewhere then, which may leave another one without.
fn settle<'a>(sources: &[&'a Device], racks: &[&[&Device]], leads: &mut Leads<'a>) {
    loop {
        let short: Vec<(Id, Feed)> = racks.iter().flat_map(|gear| without_outlet(gear, leads)).collect();
        if short.is_empty() {
            return;
        }
        leads.short.extend(short);
        leads.reach = reaches(sources, &leads.inputs, &leads.short);
    }
}

/// The transfer switches of a rack that count as being on a feed, and have no outlet there.
fn without_outlet(gear: &[&Device], leads: &Leads) -> Vec<(Id, Feed)> {
    let sources = Sources::new(gear, leads);
    let (_, inputs, _) = plan_cords(gear, leads, &sources);
    let mut out = Vec::new();
    for switch in gear.iter().filter(|d| is_transfer_switch(d) && leads.inputs_of(&d.id).is_empty()) {
        for feed in Feed::BOTH.into_iter().filter(|f| leads.feeds_on(&switch.id)[*f as usize]) {
            if !inputs.iter().any(|(id, on, _)| *id == switch.id && *on == feed) {
                out.push((switch.id.clone(), feed));
            }
        }
    }
    out
}

/// The one feed that a cord in a source is on. `None` in one that both feeds keep on, or neither.
fn feed_of_cord(source: &Device, on: Reach) -> Option<Feed> {
    match on {
        [true, false] => Some(Feed::A),
        [false, true] => Some(Feed::B),
        _ if !is_transfer_switch(source) => Some(feed_of_source(source)),
        _ => None,
    }
}

/// Gives each supply that is on no feed yet the one that fewer of the others are on. Where that
/// is even they take turns.
pub(crate) fn share_feeds(known: &[Option<Feed>]) -> Vec<Feed> {
    let mut count = Feed::BOTH.map(|feed| known.iter().filter(|k| **k == Some(feed)).count());
    let mut out: Vec<Feed> = Vec::with_capacity(known.len());
    for own in known {
        let feed = own.unwrap_or_else(|| {
            let feed = match count[0].cmp(&count[1]) {
                Ordering::Less => Feed::A,
                Ordering::Greater => Feed::B,
                Ordering::Equal => out.last().map_or(Feed::A, |last| last.other()),
            };
            count[feed as usize] += 1;
            feed
        });
        out.push(feed);
    }
    out
}

/// The feed of each supply of a unit, in the order of [`supplies_of`]: that of its cord where
/// somebody has drawn one, and else where it is planned. On gear set to both feeds that is the
/// one the other cords do not use yet, unless the supply names a feed itself. Whatever speaks of
/// a cord that nobody has drawn goes by this.
pub fn planned_feeds(device: &Device, leads: &Leads) -> Vec<Feed> {
    let supplies = supplies_of(device);
    let shared = device.power_feed == Some(PowerFeed::Both);
    let known: Vec<Option<Feed>> = supplies
        .iter()
        .map(|supply| {
            let lead = leads.in_supply(device, &supply.part.id);
            // In a transfer switch that nothing feeds it is in nothing.
            let lead = lead.filter(|(source, _)| leads.feeds_on(&source.id) != [false; 2]);
            let meant = (!shared || supply.part.feed.is_some()).then_some(supply.feed);
            match lead {
                Some((source, _)) => feed_of_cord(source, leads.feeds_on(&source.id)).or(Some(supply.feed)),
                None => meant,
            }
        })
        .collect();
    share_feeds(&known)
}

/// A supply that has lost its cord names the feed that was on, see [`keep_feeds`]. When the next
/// cord goes to that same feed, that would leave the unit with all of its cords there, and one of
/// them only because of what it was once in. It is planned like any other then.
fn forget_feeds(before: &Document, after: &mut Document) {
    let was: HashMap<&Id, (&PortRef, &PortRef)> =
        before.rack_cables.iter().map(|c| (&c.id, (&c.a_end, &c.b_end))).collect();
    let new = after.rack_cables.iter().filter(|c| was.get(&c.id) != Some(&(&c.a_end, &c.b_end)));
    let ends: Vec<&PortRef> = new.flat_map(|c| [&c.a_end, &c.b_end]).collect();
    if ends.is_empty() {
        return;
    }
    let leads = leads(after);
    let ends: BTreeSet<&Id> = ends
        .into_iter()
        .filter(|end| leads.get(&end.device_id, &end.iface_id).is_some())
        .map(|end| &end.device_id)
        .collect();
    let mut free: Vec<(Id, Vec<Id>)> = Vec::new();
    for id in ends {
        let (Some(old), Some(now)) = (before.devices.get(id.as_str()), after.devices.get(id.as_str())) else {
            continue;
        };
        if now.power_feed != Some(PowerFeed::Both) || now.parts != old.parts {
            continue;
        }
        let feeds = planned_feeds(now, &leads);
        if feeds.windows(2).any(|w| w[0] != w[1]) {
            continue;
        }
        let supplies = supplies_of(now);
        let open = supplies.iter().filter(|s| leads.in_supply(now, &s.part.id).is_none());
        let named: Vec<Id> = open.filter(|s| s.part.feed.is_some()).map(|s| s.part.id.clone()).collect();
        if !named.is_empty() && named.len() < supplies.len() {
            free.push((id.clone(), named));
        }
    }
    for (device, parts) in free {
        after.devices.update(device.as_str(), |d| {
            d.parts.iter_mut().filter(|p| parts.contains(&p.id)).for_each(|p| p.feed = None);
        });
    }
}

/// After an edit, puts supplies that lost their cord on the feed the cord was on. The plan would
/// send it back to the feed the supply was once meant for, and a rack that lost a cord would look
/// better than before.
pub fn keep_feeds(before: &Document, after: &mut Document) {
    forget_feeds(before, after);
    if before.rack_cables.len() <= after.rack_cables.len() {
        return;
    }
    let (old, new) = (leads(before), leads(after));
    // Beside a transfer switch the plan would put it in that.
    let switched: BTreeSet<Option<Id>> =
        after.devices.iter().filter(|d| is_transfer_switch(d)).map(|d| d.rack_id.clone()).collect();
    let mut kept: Vec<(Id, Vec<Id>, Feed)> = Vec::new();
    for device in before.devices.iter().filter(|d| !d.parts.is_empty()) {
        let Some(now) = after.devices.get(device.id.as_str()) else { continue };
        let supplies = supplies_of(device);
        if now.power_feed != device.power_feed || supplies_of(now) != supplies {
            continue;
        }
        let in_one = |part: &Id, leads: &Leads| {
            device
                .ports_of(part)
                .find_map(|p| leads.cords.get(&(&device.id, &p.id)).map(|(s, _)| s.id.clone()))
        };
        // The one feed that keeps a source on. In one that is on both a cord says nothing.
        let feed = |source: &Id| match old.reach.get(source) {
            Some([true, false]) => Some(Feed::A),
            Some([false, true]) => Some(Feed::B),
            _ => None,
        };
        let lost = |part: &Id| in_one(part, &old).filter(|_| in_one(part, &new).is_none());
        if is_transfer_switch(device) {
            // While a cord is in it, only that counts. After the last one all its inputs are where
            // that was, and not wherever there is something.
            if supplies.iter().all(|s| in_one(&s.part.id, &new).is_none())
                && let Some(on) = supplies.iter().find_map(|s| feed(&lost(&s.part.id)?))
                && old.reach.get(&device.id) != Some(&[true; 2])
            {
                kept.push((device.id.clone(), supplies.iter().map(|s| s.part.id.clone()).collect(), on));
            }
            continue;
        }
        // Left to itself, would any of its cords be on another feed now?
        if planned_feeds(device, &old) == planned_feeds(now, &new) && !switched.contains(&device.rack_id) {
            continue;
        }
        for supply in &supplies {
            if let Some(on) = lost(&supply.part.id).and_then(|source| feed(&source)) {
                kept.push((device.id.clone(), vec![supply.part.id.clone()], on));
            }
        }
    }
    for (device, parts, feed) in kept {
        after.devices.update(device.as_str(), |d| {
            for part in d.parts.iter_mut().filter(|p| parts.contains(&p.id)) {
                part.feed = Some(feed.into());
            }
        });
    }
}

/// The feeds that keep each source on. A strip or a UPS is on the feed it says, and on both
/// where it is plugged into a transfer switch that is. One that says no feed is on that of the
/// switch it is plugged into. The switch is on those of what it is plugged into. Until a cord of it is drawn, it counts as plugged in wherever its rack has
/// something on a feed, but for those in `short`.
fn reaches<'a>(
    sources: &[&'a Device],
    inputs: &Inputs,
    short: &BTreeSet<(Id, Feed)>,
) -> HashMap<&'a Id, Reach> {
    let mut there: HashMap<&Option<Id>, (Reach, bool)> = HashMap::new();
    for source in sources.iter().filter(|d| d.rack_id.is_some() && !is_transfer_switch(d)) {
        // What is itself in a transfer switch cannot feed one.
        let is_strip = is_pdu(source);
        if (is_strip || carries_a_feed(source)) && !is_behind_a_switch(&source.id, inputs) {
            let (feeds, strips) = there.entry(&source.rack_id).or_default();
            feeds[feed_of_source(source) as usize] = true;
            *strips |= is_strip || is_battery(source);
        }
    }
    let first = |d: &Device| -> Reach {
        if !is_transfer_switch(d) {
            return Feed::BOTH.map(|feed| feed_of_source(d) == feed);
        }
        if inputs.contains_key(&d.id) {
            return [false; 2];
        }
        // Inputs that name a feed are meant to be there, and the others are on whatever there is.
        let named: Vec<&PowerFeed> =
            supplies_of(d).iter().filter_map(|s| s.part.feed.as_ref()).collect::<Vec<_>>();
        let open = named.is_empty() || named.len() < supplies_of(d).len();
        // With no strip in the rack its power is not drawn that far.
        let has = there.get(&d.rack_id).filter(|t| t.1).map_or([false; 2], |t| t.0);
        let finds = |feed: Feed| short.is_empty() || !short.contains(&(d.id.clone(), feed));
        Feed::BOTH.map(|feed| has[feed as usize] && (open || named.contains(&&feed.into())) && finds(feed))
    };
    let mut out: HashMap<&Id, Reach> = sources.iter().map(|d| (&d.id, first(d))).collect();
    // Along the cords, which are few and may even go round.
    let cabled: Vec<&&Device> = sources.iter().filter(|d| inputs.contains_key(&d.id)).collect();
    for _ in 0..=cabled.len() {
        let mut same = true;
        for source in &cabled {
            let behind = |(from, _): &(&Device, &Id)| out.get(&from.id).copied().unwrap_or_default();
            let mut now = out[&source.id];
            let says_none = !is_transfer_switch(source) && source.power_feed.is_none();
            for (cord, from) in inputs[&source.id].iter().map(|cord| (cord, behind(cord))) {
                if says_none && is_transfer_switch(cord.0) && from != [false; 2] {
                    now = from;
                } else if is_transfer_switch(source) || from == [true; 2] {
                    now = [now[0] || from[0], now[1] || from[1]];
                }
            }
            same &= out.insert(&source.id, now) == Some(now);
        }
        if same {
            break;
        }
    }
    out
}

/// Whether a source is plugged into a transfer switch, at once or through others.
fn is_behind_a_switch(source: &Id, inputs: &Inputs) -> bool {
    let (mut seen, mut next) = (BTreeSet::from([source]), vec![source]);
    while let Some(at) = next.pop() {
        for (from, _) in inputs.get(at).into_iter().flatten() {
            if is_transfer_switch(from) {
                return true;
            }
            if seen.insert(&from.id) {
                next.push(&from.id);
            }
        }
    }
    false
}

/// Whether gear can be plugged straight into a UPS: it is said which feed it carries, and it has
/// outlets. It is a source of the rack then, as a strip is.
pub fn is_battery(device: &Device) -> bool {
    carries_a_feed(device)
        && device.power_feed != Some(PowerFeed::Both)
        && device.interfaces.iter().any(|p| is_outlet(device, p))
}

/// The sources of one rack, as its cords see them.
struct Sources<'a> {
    /// Strips on one feed, with the feed. A transfer switch with only one input is one of them.
    strips: Vec<(&'a Device, Feed)>,
    /// UPS units with outlets, with their feed. A strip comes first, and they take what is left.
    batteries: Vec<(&'a Device, Feed)>,
    /// What a source that nobody has cabled can be in: neither is behind a transfer switch.
    free: BTreeSet<Id>,
    switches: Vec<&'a Device>,
    /// What stays on when either feed fails.
    kept: BTreeSet<Id>,
    /// Transfer switches that nothing feeds.
    dead: BTreeSet<Id>,
    reach: HashMap<Id, Reach>,
}

impl<'a> Sources<'a> {
    fn new(gear: &[&'a Device], leads: &Leads) -> Self {
        let sources: Vec<&Device> =
            gear.iter().copied().filter(|d| d.device_type == DeviceType::Ups).collect();
        let known = &leads.reach;
        // Those of the rack, and those elsewhere that something in it is plugged into.
        let ports = gear.iter().filter(|_| !leads.cords.is_empty()).flat_map(|d| {
            let named = d.interfaces.iter().filter(|p| p.part_id.is_some());
            named.filter_map(|p| leads.cords.get(&(&d.id, &p.id)))
        });
        let ids = sources.iter().map(|d| &d.id).chain(ports.map(|(source, _)| &source.id));
        let reach: HashMap<Id, Reach> = ids.filter_map(|id| Some((id.clone(), *known.get(id)?))).collect();
        let mut out = Self {
            strips: Vec::new(),
            batteries: Vec::new(),
            free: BTreeSet::new(),
            switches: Vec::new(),
            kept: reach.iter().filter(|(_, on)| **on == [true; 2]).map(|(id, _)| id.clone()).collect(),
            dead: BTreeSet::new(),
            reach,
        };
        let own = |d: &&&'a Device| !is_transfer_switch(d) && (is_pdu(d) || is_battery(d));
        out.batteries = gear.iter().filter(|d| is_battery(d)).map(|d| (*d, feed_of_source(d))).collect();
        let free = gear.iter().filter(own).filter(|d| !is_behind_a_switch(&d.id, &leads.inputs));
        out.free = free.map(|d| d.id.clone()).collect();
        let drawn = gear.iter().any(|d| own(&d));
        let mut pdus: Vec<&Device> = gear.iter().copied().filter(|d| is_pdu(d)).collect();
        pdus.sort_by(|a, b| a.ru.cmp(&b.ru).then_with(|| a.id.cmp(&b.id)));
        for pdu in pdus {
            if !is_transfer_switch(pdu) {
                out.strips.push((pdu, feed_of_source(pdu)));
                continue;
            }
            match out.reach.get(&pdu.id).copied().unwrap_or_default() {
                [false, false] if drawn || leads.inputs.contains_key(&pdu.id) => {
                    out.dead.insert(pdu.id.clone());
                    out.switches.push(pdu);
                }
                // Nobody has drawn what it hangs on, so nothing is said against it.
                [false, false] => {
                    out.kept.insert(pdu.id.clone());
                    out.switches.push(pdu);
                }
                [a, b] if drawn && a != b => out.strips.push((pdu, if a { Feed::A } else { Feed::B })),
                _ => out.switches.push(pdu),
            }
        }
        out
    }

    /// The nearest strip on a feed, or else a UPS, for the cord of another source that nobody has
    /// drawn.
    fn nearest(&self, feed: Feed, taker: &Device) -> Option<&'a Device> {
        let gap = |s: &Device| s.ru.unwrap_or(1).abs_diff(taker.ru.unwrap_or(1));
        let near = |all: &[(&'a Device, Feed)]| {
            let fits = all.iter().filter(|(s, on)| {
                *on == feed && s.id != taker.id && !is_transfer_switch(s) && self.free.contains(&s.id)
            });
            fits.map(|(s, _)| *s).min_by_key(|s| gap(s))
        };
        near(&self.strips).or_else(|| near(&self.batteries))
    }

    /// Where the cords of strips are that nobody has drawn: in the UPS on their feed, as far as
    /// there is one.
    fn waiting(&self, leads: &Leads) -> Vec<(&'a Device, &'a Device)> {
        let loose = |d: &&Device| leads.inputs_of(&d.id).is_empty();
        let strips = self.strips.iter().filter(|(d, _)| !is_transfer_switch(d) && loose(d));
        let near = |feed: Feed, d: &'a Device| {
            let fits = self.batteries.iter().filter(|(s, on)| *on == feed && self.free.contains(&s.id));
            fits.map(|(s, _)| *s).min_by_key(|s| s.ru.unwrap_or(1).abs_diff(d.ru.unwrap_or(1)))
        };
        strips.filter_map(|(d, feed)| Some((*d, near(*feed, d)?))).collect()
    }
}

/// An input of a transfer switch that nobody has cabled: the switch, the feed and the outlet.
type Input = (Id, Feed, Plug);

/// An outlet for an input that has no power, by the switch and the supply.
type Offer = (Id, Id, Plug);

/// Plugs every cord into the free outlet nearest its own height, from the top of
/// the rack down, so cords run short and level. Never doubles up an outlet. A cord that is
/// recorded goes where it is recorded.
///
/// A transfer switch is there for gear that hangs on one feed, so that takes its outlets first.
/// The inputs of the switches themselves come after the gear, each with its feed. Last is the other
/// input of a switch of which one is drawn: it counts as in nothing, and only gets an offer.
fn plan_cords(
    gear: &[&Device],
    leads: &Leads,
    sources: &Sources,
) -> (Vec<PowerCord>, Vec<Input>, Vec<Offer>) {
    let Sources { strips, batteries, kept, dead, .. } = sources;
    let switches: Vec<&Device> = sources.switches.iter().copied().filter(|d| kept.contains(&d.id)).collect();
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
        for (supply, feed) in supplies.into_iter().zip(planned_feeds(unit, leads)) {
            let lead = unit
                .ports_of(&supply.part.id)
                .find_map(|p| leads.cords.get(&(&unit.id, &p.id)))
                .filter(|(source, _)| !dead.contains(&source.id));
            let plug = lead.map(|(source, port)| Plug {
                strip: source.id.clone(),
                port: (*port).clone(),
                outlet: source.interface(port.as_str()).map_or(String::new(), |p| p.name.clone()),
            });
            wanted.push((unit, Some(supply.part.id.clone()), feed, plug));
        }
    }
    // An outlet with a strip, a UPS or a switch in it is taken too.
    let chained: Vec<(&Id, &Id)> =
        leads.inputs.values().flatten().map(|(source, port)| (&source.id, *port)).collect();
    // A supply that names its feed is meant to be there, and not in a switch.
    let is_named = |unit: &Device, part: &Option<Id>| {
        let mut parts = unit.parts.iter().filter(|p| Some(&p.id) == part.as_ref());
        parts.any(|p| p.feed.is_some())
    };
    // What the cord of a supply, or of the input of a switch on a feed, has to go in.
    let takes = |unit: &Device, inlet: Option<&Interface>| {
        inlet.map_or(Connector::Unknown, |port| connector(unit, port))
    };
    let into = |unit: &Device, part: &Option<Id>| {
        takes(unit, part.as_ref().and_then(|part| unit.ports_of(part).next()))
    };
    let mut switched = Outlets::new(switches.iter());
    for plug in wanted.iter().filter_map(|(.., plug)| plug.as_ref()) {
        switched.take(&plug.strip, &plug.port);
    }
    chained.iter().for_each(|(source, port)| switched.take(source, port));
    if !switches.is_empty() {
        for own in wanted.chunk_by_mut(|a, b| a.0.id == b.0.id) {
            let (unit, on) = (own[0].0, own[0].2);
            if own.iter().any(|(_, _, feed, _)| *feed != on) {
                continue;
            }
            let there = |plug: &Option<Plug>| plug.as_ref().is_some_and(|p| kept.contains(&p.strip));
            let has = own.iter().filter(|(.., plug)| there(plug)).count();
            let needs = supplies_needed(unit).clamp(1, own.len()).saturating_sub(has);
            for (_, part, _, plug) in own
                .iter_mut()
                .filter(|(_, part, _, plug)| plug.is_none() && !is_named(unit, part))
                .take(needs)
            {
                *plug = switched.take_nearest(centre(unit), into(unit, part));
            }
        }
    }
    let waiting = sources.waiting(leads);
    let mut cords = Vec::new();
    let (mut inputs, mut offers) = (Vec::new(), Vec::new());
    for feed in Feed::BOTH {
        let on = |halves: bool| {
            let own = strips.iter().filter(move |s| s.1 == feed && is_transfer_switch(s.0) == halves);
            let mut outlets = Outlets::new(own.map(|s| &s.0));
            for plug in wanted.iter().filter_map(|(.., plug)| plug.as_ref()) {
                outlets.take(&plug.strip, &plug.port);
            }
            chained.iter().for_each(|(source, port)| outlets.take(source, port));
            outlets
        };
        // A transfer switch with one input has nothing over the strip that it is in, so it comes last.
        let (mut outlets, mut halves) = (on(false), on(true));
        // What the strips have no outlet for goes into the UPS itself, where that has any left.
        let mut spare = Outlets::new(batteries.iter().filter(|s| s.1 == feed).map(|s| &s.0));
        for plug in wanted.iter().filter_map(|(.., plug)| plug.as_ref()) {
            spare.take(&plug.strip, &plug.port);
        }
        chained.iter().for_each(|(source, port)| spare.take(source, port));
        for (taker, from) in waiting.iter().filter(|(_, from)| feed_of_source(from) == feed) {
            let none = Connector::Unknown;
            spare.take_on(&from.id, centre(taker), none).or_else(|| spare.take_nearest(centre(taker), none));
        }
        // The switches whose inputs are on this feed, where nobody has drawn them. With no strip there
        // they go in a UPS, and before the gear.
        let is_loose = |d: &&&Device| is_transfer_switch(d) && leads.inputs_of(&d.id).is_empty();
        let is_on = |d: &&&Device| sources.reach.get(&d.id).is_some_and(|on| on[feed as usize]);
        let loose: Vec<&Device> = gear.iter().filter(is_loose).filter(is_on).copied().collect();
        let into_one = |outlets: &mut Outlets, switch: &Device, inlet: Option<&Interface>| {
            let takes = takes(switch, inlet);
            let own = sources.nearest(feed, switch);
            own.and_then(|s| outlets.take_on(&s.id, centre(switch), takes))
                .or_else(|| outlets.take_among(&sources.free, centre(switch), takes))
        };
        let mut plugged: Vec<Input> = Vec::new();
        for switch in &loose {
            if sources.nearest(feed, switch).is_some_and(is_battery) {
                plugged.extend(
                    into_one(&mut spare, switch, input_of(switch, feed))
                        .map(|plug| (switch.id.clone(), feed, plug)),
                );
            }
        }
        for (unit, supply, _, plug) in wanted.iter().filter(|(_, _, on, _)| *on == feed) {
            let mut plug = plug
                .clone()
                .or_else(|| outlets.take_nearest(centre(unit), into(unit, supply)))
                .or_else(|| spare.take_nearest(centre(unit), into(unit, supply)))
                .or_else(|| halves.take_nearest(centre(unit), into(unit, supply)));
            if !(strips.is_empty() && batteries.is_empty()) && !is_named(unit, supply) {
                // Where its own feed has no outlet left, one of the switch is better than none.
                plug = plug.or_else(|| switched.take_nearest(centre(unit), into(unit, supply)));
            }
            let drawn = supply.as_ref().is_some_and(|part| leads.in_supply(unit, part).is_some());
            cords.push(PowerCord { device: unit.id.clone(), supply: supply.clone(), feed, plug, drawn });
        }
        for switch in loose {
            if !plugged.iter().any(|(id, ..)| *id == switch.id) {
                let inlet = input_of(switch, feed);
                let plug =
                    into_one(&mut outlets, switch, inlet).or_else(|| into_one(&mut spare, switch, inlet));
                plugged.extend(plug.map(|plug| (switch.id.clone(), feed, plug)));
            }
        }
        inputs.extend(plugged);
        for switch in gear.iter().filter(|d| is_transfer_switch(d) && !leads.inputs_of(&d.id).is_empty()) {
            if left_open(sources.reach.get(&switch.id).copied().unwrap_or_default()) != feed {
                continue;
            }
            for supply in supplies_of(switch) {
                let id = &supply.part.id;
                if leads.in_supply(switch, id).is_none() {
                    let inlet = switch.ports_of(id).next();
                    let plug =
                        into_one(&mut outlets, switch, inlet).or_else(|| into_one(&mut spare, switch, inlet));
                    offers.extend(plug.map(|plug| (switch.id.clone(), id.clone(), plug)));
                }
            }
        }
    }
    (cords, inputs, offers)
}

/// The feed for the other inputs of a transfer switch, beside those that are drawn.
fn left_open(on: Reach) -> Feed {
    if on == [false, true] { Feed::A } else { Feed::B }
}

/// The inlet of a transfer switch for a feed: the first is for A. With only one, that is both.
fn input_of(switch: &Device, feed: Feed) -> Option<&Interface> {
    let supplies = supplies_of(switch);
    let supply = supplies.get(feed as usize).or(supplies.first())?;
    switch.ports_of(&supply.part.id).next()
}

/// What is on a source.
#[derive(Clone, Copy, Debug, Default)]
struct Carried {
    used: usize,
    normal: f64,
    /// When feed A fails, and when feed B does.
    fails: [f64; 2],
}

/// Puts what is on a source on what that is plugged into as well, so that a strip knows of the
/// load of a transfer switch.
fn pass_on(
    gear: &[&Device],
    leads: &Leads,
    sources: &Sources,
    planned: &[Input],
    carried: &mut HashMap<Id, Carried>,
) {
    let waiting = sources.waiting(leads);
    let into = waiting.iter().map(|(_, source)| &source.id);
    for source in into.chain(planned.iter().map(|(.., plug)| &plug.strip)) {
        carried.entry(source.clone()).or_default().used += 1;
    }
    let own = carried.clone();
    for device in gear.iter().filter(|d| d.device_type == DeviceType::Ups) {
        let load = own.get(&device.id).copied().unwrap_or_default();
        let mut on = vec![(&device.id, load)];
        let mut seen = BTreeSet::from([&device.id]);
        while let Some((at, load)) = on.pop() {
            let mut inputs: Vec<(&Id, Reach)> = Vec::new();
            for (source, _) in leads.inputs_of(at) {
                inputs.push((&source.id, sources.reach.get(&source.id).copied().unwrap_or_default()));
                if *at == device.id {
                    carried.entry(source.id.clone()).or_default().used += 1;
                }
            }
            for (_, feed, plug) in planned.iter().filter(|(id, ..)| id == at) {
                inputs.push((&plug.strip, Feed::BOTH.map(|f| f == *feed)));
            }
            for (i, (source, _)) in inputs.iter().enumerate() {
                // The first input has it, and the next one that is on takes over.
                let mut fails = [0.; 2];
                for failed in Feed::BOTH {
                    let holds = |(_, reach): &(&Id, Reach)| reach[failed.other() as usize];
                    if inputs.iter().position(holds) == Some(i) {
                        fails[failed as usize] = load.fails[failed as usize];
                    }
                }
                let part = Carried { used: 0, normal: if i == 0 { load.normal } else { 0. }, fails };
                let there = carried.entry((*source).clone()).or_default();
                there.normal += part.normal;
                there.fails = [there.fails[0] + part.fails[0], there.fails[1] + part.fails[1]];
                if seen.insert(source) {
                    on.push((source, part));
                }
            }
        }
    }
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
    /// It is a UPS. What it carries is weighed with the others of its feed: see [`UpsLoad`].
    pub is_ups: bool,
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
    /// The sources that stay on when either feed fails: transfer switches, and what is behind one.
    kept: BTreeSet<Id>,
    /// Transfer switches that nothing feeds.
    dead: BTreeSet<Id>,
    /// The feeds on the inputs of each transfer switch, by its name.
    pub inputs: BTreeMap<Id, (String, Reach)>,
    /// The cords of the inputs of transfer switches. One without a plug has no power.
    input_cords: Vec<PowerCord>,
    /// Outlets for those of them that have no power beside one that has.
    offers: Vec<Offer>,
    /// What each strip and each transfer switch of the rack is plugged into.
    fed_by: BTreeMap<Id, Vec<Id>>,
    /// The feeds on which an input that nobody has drawn finds no outlet, by the switch.
    short: HashMap<Id, Vec<Feed>>,
    /// Whether the feeds could carry all that is meant to be on them, with an outlet or without:
    /// so gear that loses its outlet is no relief.
    pub overbooked: bool,
    /// Whether enough is drawn to weigh the power: there is a strip, or every cord is in something.
    pub weighed: bool,
    /// Cords of supplies that somebody has drawn, and all that count as plugged in.
    pub drawn: (usize, usize),
    /// What all this goes by as if it were in use, and is not.
    pub not_in_use: NotInUse,
    /// The power as it is today, with only what is in use. Absent where that is all there is.
    present: Option<Box<RackPower>>,
    /// Gear with every cord in something that is not in use, so that it has no power today.
    stranded: BTreeSet<Id>,
}

/// The power of every rack, in the order of the row, as it will be and as it is today.
pub fn of_racks(document: &Document) -> Vec<RackPower> {
    let fleet = Fleet::new(document);
    let recorded = leads(document);
    let today = in_use(document, &recorded);
    let today = today.as_ref().map(|(there, stranded)| (Fleet::new(there), leads(there), stranded));
    let of = |rack: &&Rack| {
        let gear = fleet.gear_in(rack.id.as_str());
        let mut power = RackPower::with_leads(rack, gear, &recorded);
        if let Some((fleet, leads, stranded)) = &today {
            power.set_present(rack, gear, fleet.gear_in(rack.id.as_str()), leads, stranded);
        }
        power
    };
    fleet.racks().iter().map(of).collect()
}

/// The same for one rack, without a look at the gear of the others.
pub fn of_rack(document: &Document, rack: &Id) -> Option<RackPower> {
    let own = document.racks.get(rack.as_str())?;
    // What [`Fleet`] has for one rack.
    let gear = |document: &'_ Document| -> Vec<Id> {
        let is_in = |d: &&Device| has_slot(d) && d.rack_id.as_ref() == Some(rack);
        document.devices.iter().filter(is_in).map(|d| d.id.clone()).collect()
    };
    let of = |document, ids: &[Id]| -> Vec<&Device> {
        let document: &Document = document;
        ids.iter().filter_map(|id| document.devices.get(id.as_str())).collect()
    };
    let ids = gear(document);
    let (gear, recorded) = (of(document, &ids), leads(document));
    let mut power = RackPower::with_leads(own, &gear, &recorded);
    if let Some((there, stranded)) = in_use(document, &recorded) {
        power.set_present(own, &gear, &of(&there, &ids), &leads(&there), &stranded);
    }
    Some(power)
}

/// The racks with only what is in use, where something else stands there or gives power too, and the
/// gear with every cord in something that is not in use. One such cord beside others is left out: it
/// takes no outlet, and the others stay on their feeds. Lifelines has it the same way.
fn in_use(document: &Document, recorded: &Leads) -> Option<(Document, BTreeSet<Id>)> {
    let has_part = |d: &Device| d.rack_id.is_some() || d.device_type == DeviceType::Ups;
    if !document.devices.iter().any(|d| has_part(d) && not_yet_or_no_more(d)) {
        return None;
    }
    let mut out = Document::new("");
    out.racks = document.racks.clone();
    out.locations = document.locations.clone();
    out.rack_cables = document.rack_cables.clone();
    let mut stranded = BTreeSet::new();
    for device in document.devices.iter().filter(|d| has_part(d) && !not_yet_or_no_more(d)) {
        let supplies = supplies_of(device);
        let is_gone =
            |part: &Id| recorded.in_supply(device, part).is_some_and(|(s, _)| not_yet_or_no_more(s));
        let gone: Vec<Id> = supplies.iter().map(|s| s.part.id.clone()).filter(is_gone).collect();
        if gone.is_empty() || device.device_type == DeviceType::Ups {
            out.devices.insert(device.clone());
            continue;
        }
        if gone.len() == supplies.len() {
            stranded.insert(device.id.clone());
            continue;
        }
        let mut own = device.clone();
        for (supply, feed) in supplies.iter().zip(planned_feeds(device, recorded)) {
            let mut parts = own.parts.iter_mut();
            if let Some(part) = parts.find(|p| p.id == supply.part.id) {
                part.feed = Some(feed.into());
            }
        }
        own.parts.retain(|p| !gone.contains(&p.id));
        own.interfaces.retain(|p| p.part_id.as_ref().is_none_or(|part| !gone.contains(part)));
        out.devices.insert(own);
    }
    Some((out, stranded))
}

impl RackPower {
    /// `gear` is what is mounted in `rack`, as [`Fleet::gear_in`] gives it.
    pub fn new(rack: &Rack, gear: &[&Device]) -> Self {
        Self::with_leads(rack, gear, &Leads::new())
    }

    /// The same, with the cords that are recorded: see [`leads`].
    pub fn with_leads(rack: &Rack, gear: &[&Device], leads: &Leads) -> Self {
        let mut alone = Leads::new();
        let leads = if leads.reach.is_empty() {
            let own: Vec<&Device> =
                gear.iter().copied().filter(|d| d.device_type == DeviceType::Ups).collect();
            alone.reach = reaches(&own, &alone.inputs, &alone.short);
            settle(&own, &[gear], &mut alone);
            &alone
        } else {
            leads
        };
        let sources = Sources::new(gear, leads);
        let (cords, planned, offers) = plan_cords(gear, leads, &sources);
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
        let mut ups: BTreeMap<Feed, UpsLoad> = BTreeMap::new();
        let load_of = |device: &Device, feed| StripLoad {
            strip: device.id.clone(),
            name: device.name.clone(),
            load: Load::new(feed, strip_rating(device)),
            rating: rating_label(device),
            outlets: device.interfaces.iter().filter(|p| is_outlet(device, p)).count(),
            outlets_used: 0,
            is_ups: !is_pdu(device),
        };
        // In the order of the gear, as the lists have them.
        for device in gear {
            if let Some((_, feed)) = sources.strips.iter().find(|(s, _)| s.id == device.id) {
                strips.push(load_of(device, *feed));
            } else if is_pdu(device) {
                switches.push(SwitchLoad { strip: load_of(device, Feed::A), when_fails: [0.; 2] });
            } else if carries_a_feed(device)
                && device.power_feed != Some(PowerFeed::Both)
                && let Some(output) = positive(device.rated_watts)
            {
                let feed = feed_of_source(device);
                if is_battery(device) {
                    strips.push(load_of(device, feed));
                }
                let backing = ups.entry(feed).or_insert_with(|| UpsLoad {
                    units: Vec::new(),
                    names: Vec::new(),
                    load: Load::new(feed, Some(0.)),
                });
                backing.units.push(device.id.clone());
                backing.names.push(device.name.clone());
                backing.load.rated = backing.load.rated.map(|r| r + output);
            } else if is_battery(device) {
                strips.push(load_of(device, feed_of_source(device)));
            }
        }

        let modelled = !strips.is_empty();
        let is_kept = |c: &PowerCord| c.plug.as_ref().is_some_and(|p| sources.kept.contains(&p.strip));
        let mut carried: HashMap<Id, Carried> = HashMap::new();
        // What is meant to be on each feed alone, should the other one fail.
        let mut meant = [0_f64; 2];
        for device in gear {
            let Some(mine) = by_device.get(&device.id) else { continue };
            let watts = figure(device.watts);
            for feed in Feed::BOTH {
                if mine.iter().any(|&i| cords[i].feed == feed && !is_kept(&cords[i])) {
                    meant[feed as usize] += watts;
                }
            }
            let live: Vec<&PowerCord> =
                mine.iter().map(|&i| &cords[i]).filter(|c| !modelled || c.plug.is_some()).collect();
            let share = 1. / live.len().max(1) as f64;
            // When one feed fails, the cords that are left share the whole draw: those on the
            // other, and those in what stays on.
            let left =
                |on: Feed| 1. / live.iter().filter(|c| c.feed == on || is_kept(c)).count().max(1) as f64;
            for cord in &live {
                let holds = |failed: Feed| cord.feed != failed || is_kept(cord);
                if let Some(plug) = &cord.plug {
                    let own = carried.entry(plug.strip.clone()).or_default();
                    own.used += 1;
                    own.normal += watts * share;
                    for failed in Feed::BOTH.into_iter().filter(|f| holds(*f)) {
                        own.fails[failed as usize] += watts * left(failed.other());
                    }
                }
                for on in Feed::BOTH.into_iter().filter(|on| *on == cord.feed || is_kept(cord)) {
                    if let Some(backing) = ups.get_mut(&on) {
                        backing.load.add(watts, if on == cord.feed { share } else { 0. }, left(on));
                    }
                }
            }
        }
        pass_on(gear, leads, &sources, &planned, &mut carried);
        for strip in &mut strips {
            let Some(own) = carried.get(&strip.strip) else { continue };
            strip.outlets_used = own.used;
            strip.load.normal = own.normal;
            strip.load.failover = match sources.kept.contains(&strip.strip) {
                true => own.fails[0].max(own.fails[1]),
                false => own.fails[strip.load.feed.other() as usize],
            };
        }
        for switch in &mut switches {
            if let Some(own) = carried.get(&switch.strip.strip) {
                switch.strip.outlets_used = own.used;
                switch.strip.load.normal = own.normal;
                switch.when_fails = own.fails;
            }
            let [a, b] = switch.when_fails;
            switch.strip.load.feed = if a > b { Feed::B } else { Feed::A };
            switch.strip.load.failover = a.max(b);
        }
        let ups: Vec<UpsLoad> = ups.into_values().collect();
        let overbooked = Feed::BOTH.into_iter().any(|feed| {
            let on = || strips.iter().filter(|s| s.load.feed == feed);
            let holds: Option<f64> = on().map(|s| s.load.rated).sum();
            let batteries = ups.iter().find(|u| u.load.feed == feed).and_then(|u| u.load.rated);
            let most = holds.filter(|_| on().next().is_some());
            most.into_iter().chain(batteries).any(|most| meant[feed as usize] > most)
        });
        let is_fed = |c: &PowerCord| {
            let on = |p: &Plug| sources.reach.get(&p.strip).is_some_and(|on| *on != [false; 2]);
            c.plug.as_ref().is_some_and(on)
        };
        let mut input_cords = Vec::new();
        for switch in gear.iter().filter(|d| is_transfer_switch(d)) {
            let supplies = supplies_of(switch);
            let on = sources.reach.get(&switch.id).copied().unwrap_or_default();
            let cabled = leads.inputs_of(&switch.id).first();
            // The first input is for A, unless both are meant to be on B. Beside one that is drawn the
            // others are for the other feed.
            let is_b = |i: usize| supplies.get(i).is_some_and(|s| s.part.feed == Some(PowerFeed::B));
            let first = match cabled {
                None if on == [false, true] && (supplies.len() == 1 || is_b(0)) => Feed::B,
                _ => Feed::A,
            };
            for (i, supply) in supplies.iter().enumerate() {
                let lead = leads.in_supply(switch, &supply.part.id);
                let of = |source: &Device| {
                    sources.reach.get(&source.id).or_else(|| leads.reach.get(&source.id)).copied()
                };
                let (feed, plug) = match lead {
                    Some((source, port)) => {
                        let on = of(source).unwrap_or_default();
                        let feed = if on == [false, true] { Feed::B } else { Feed::A };
                        let outlet =
                            source.interface(port.as_str()).map_or(String::new(), |p| p.name.clone());
                        let plug = Plug { strip: source.id.clone(), port: port.clone(), outlet };
                        (feed, (on != [false; 2]).then_some(plug))
                    }
                    None if cabled.is_some() => (left_open(on), None),
                    None => {
                        let feed = if i % 2 == 0 { first } else { first.other() };
                        let own = planned.iter().find(|(id, on, _)| *id == switch.id && *on == feed);
                        (feed, own.filter(|_| i < 2).map(|(.., plug)| plug.clone()))
                    }
                };
                let supply = Some(supply.part.id.clone());
                input_cords.push(PowerCord {
                    device: switch.id.clone(),
                    supply,
                    feed,
                    plug,
                    drawn: lead.is_some(),
                });
            }
        }
        // How many of the cords are drawn. One without an outlet, and the second input of a switch
        // of which only the first is plugged in, count as nothing and are said elsewhere.
        let mut drawn = (0, 0);
        for cord in cords.iter().filter(|c| c.supply.is_some()).chain(&input_cords) {
            drawn.0 += usize::from(cord.drawn);
            drawn.1 += usize::from(cord.drawn || cord.plug.is_some());
        }
        let mut short: HashMap<Id, Vec<Feed>> = HashMap::new();
        for (switch, feed) in &leads.short {
            short.entry(switch.clone()).or_default().push(*feed);
        }
        let inputs = gear.iter().filter(|d| is_transfer_switch(d)).map(|d| {
            let on = sources.reach.get(&d.id).copied().unwrap_or_default();
            (d.id.clone(), (d.name.clone(), on))
        });
        let mut fed_by: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
        for source in gear.iter().filter(|d| is_pdu(d)) {
            let drawn = leads.inputs_of(&source.id).iter().map(|(from, _)| from.id.clone());
            let own = planned.iter().filter(|(id, ..)| *id == source.id).map(|(.., plug)| plug.strip.clone());
            let into: Vec<Id> = drawn.chain(own).collect();
            if !into.is_empty() {
                fed_by.insert(source.id.clone(), into);
            }
        }
        let mut not_in_use = NotInUse::default();
        let counts = |d: &&&Device| {
            by_device.contains_key(&d.id)
                || is_transfer_switch(d)
                || strips.iter().any(|s| s.strip == d.id)
                || ups.iter().any(|u| u.units.contains(&d.id))
        };
        gear.iter().filter(|d| not_yet_or_no_more(d)).filter(counts).for_each(|d| not_in_use.add(d));
        // A cord can go to a strip of another rack, and that hangs on something too.
        let own = gear.iter().flat_map(|d| {
            let supplies = d.interfaces.iter().filter(|p| p.part_id.is_some());
            let plugged = supplies.filter_map(|p| leads.cords.get(&(&d.id, &p.id)));
            let inputs = leads.inputs_of(&d.id).iter();
            plugged.chain(inputs).map(|(source, _)| *source)
        });
        let mut next: Vec<&Device> = own.collect();
        let mut seen = HashSet::new();
        while let Some(source) = next.pop() {
            if seen.insert(&source.id) {
                not_in_use.add(source);
                next.extend(leads.inputs_of(&source.id).iter().map(|(source, _)| *source));
            }
        }
        Self {
            rack: rack.id.clone(),
            not_in_use,
            weighed: modelled || cords.iter().all(is_fed),
            drawn,
            inputs: inputs.collect(),
            input_cords,
            fed_by,
            offers,
            short,
            overbooked,
            cords,
            strips,
            switches,
            ups,
            by_device,
            needs,
            kept: sources.kept,
            dead: sources.dead,
            present: None,
            stranded: BTreeSet::new(),
        }
    }

    /// Whether anything has power from a feed, a transfer switch included.
    fn has_load_on(&self, feed: Feed) -> bool {
        let direct = |c: &PowerCord| c.feed == feed && !self.is_switched(c) && self.is_live(c);
        self.cords.iter().any(direct) || self.inputs.values().any(|(_, on)| on[feed as usize])
    }

    /// Takes in what the rack is today: `there` is its gear that is in use.
    fn set_present(
        &mut self,
        rack: &Rack,
        gear: &[&Device],
        there: &[&Device],
        leads: &Leads,
        stranded: &BTreeSet<Id>,
    ) {
        if self.not_in_use == NotInUse::default() {
            return;
        }
        let mut present = Self::with_leads(rack, there, leads);
        present.stranded = gear.iter().map(|d| &d.id).filter(|id| stranded.contains(*id)).cloned().collect();
        self.present = Some(Box::new(present));
    }

    /// The rack as it is today, which every answer about a failure goes by. Where none of its gear is
    /// in use, it is as it will be: whoever plans a rack wants to know what will go dark.
    pub fn today(&self) -> &Self {
        let there = self.present.as_deref().filter(|p| p.powered() > 0 || !p.stranded.is_empty());
        there.unwrap_or(self)
    }

    /// What to say beside a test of the feeds in this rack of what is not in use.
    pub fn not_in_use_words(&self) -> Option<String> {
        FeedFailure::new(Feed::A, [self]).not_in_use()
    }

    /// Gear that is off today or goes dark when a feed fails, and will not once all is there.
    pub fn until_built(&self) -> Vec<Id> {
        let today = self.today();
        if std::ptr::eq(today, self) {
            return Vec::new();
        }
        let mut later = BTreeSet::new();
        for feed in Feed::BOTH {
            let mut failure = FeedFailure::new(feed, []);
            failure.add_one(self);
            later.extend(failure.dark.into_keys());
        }
        let open = today.by_device.keys().filter(|_| today.is_open() && !self.is_open());
        let now = today.at_risk().into_keys().chain(open.cloned());
        let now: BTreeSet<Id> = now.filter(|id| !later.contains(id)).collect();
        now.into_iter().collect()
    }

    /// The cord of one supply, also one of the inputs of a transfer switch.
    pub fn cord_in(&self, device: &Id, supply: &Id) -> Option<&PowerCord> {
        let inputs = self.input_cords.iter().filter(|c| c.device == *device);
        self.cords_of(device).chain(inputs).find(|c| c.supply.as_ref() == Some(supply))
    }

    /// The outlet for a cord that nobody has drawn: the one that it counts as in or, for an input
    /// that has no power, the one to put it in.
    pub fn outlet_for<'p>(&'p self, cord: &'p PowerCord) -> Option<&'p Plug> {
        let own =
            |(switch, supply, _): &&Offer| *switch == cord.device && Some(supply) == cord.supply.as_ref();
        cord.plug.as_ref().or_else(|| Some(&self.offers.iter().find(own)?.2))
    }

    /// Where the plan has a cord between a unit and a source that nobody has drawn: the supply
    /// and the outlet.
    pub fn planned_between(&self, unit: &Id, source: &Id) -> impl Iterator<Item = (&Id, &Plug)> {
        let inputs = self.input_cords.iter().filter(|c| c.device == *unit);
        let waiting = self.cords_of(unit).chain(inputs).filter(|c| !c.drawn);
        waiting.filter_map(|c| c.supply.as_ref().zip(self.outlet_for(c))).filter(|(_, p)| p.strip == *source)
    }

    /// What the input of a transfer switch on a feed is in.
    pub fn input_on(&self, switch: &Id, feed: Feed) -> Option<&Id> {
        let mut own = self.input_cords.iter().filter(|c| c.device == *switch && c.feed == feed);
        own.find_map(|c| c.plug.as_ref()).map(|p| &p.strip)
    }

    /// The gear that has no power now, with both feeds there.
    pub fn dark_now(&self) -> BTreeSet<Id> {
        let dark = FeedFailure::new(Feed::A, [self]).dark.into_iter();
        dark.filter(|(_, why)| *why == DarkReason::Unpowered).map(|(id, _)| id).collect()
    }

    /// The gear that goes dark when a feed fails, without what is dark already.
    pub fn dark_if(&self, failed: Feed) -> BTreeSet<Id> {
        let dark = FeedFailure::new(failed, [self]).dark.into_iter();
        dark.filter(|(_, why)| *why != DarkReason::Unpowered).map(|(id, _)| id).collect()
    }

    /// Whether nobody can say what a failure does here: gear needs power, and neither a strip is
    /// drawn that it could come from nor a UPS that carries a feed.
    pub fn is_open(&self) -> bool {
        !self.weighed && self.powered() > 0
    }

    /// A feed on which no cord is drawn while the other one has some, with how many wait there.
    pub fn undrawn_feed(&self) -> Option<(Feed, usize)> {
        let on = |feed: Feed| {
            let counts = |c: &&PowerCord| c.supply.is_some() && (c.drawn || c.plug.is_some());
            self.cords.iter().filter(counts).filter(move |c| c.feed == feed && !self.is_switched(c))
        };
        let none = |feed: Feed| on(feed).next().is_some() && on(feed).all(|c| !c.drawn);
        let feed = Feed::BOTH.into_iter().find(|f| none(*f) && on(f.other()).any(|c| c.drawn))?;
        Some((feed, on(feed).count()))
    }

    /// How the load of a rack sits on its feeds, without what a transfer switch carries: that is
    /// on whichever feed is there.
    pub fn balance(&self, gear: &[&Device]) -> FeedBalance {
        FeedBalance::of(gear.iter().copied().filter(|d| !self.cords_of(&d.id).any(|c| self.is_switched(c))))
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
        if let Some((_, on)) = self.inputs.get(device) {
            // One input that gives power is enough for a transfer switch. Where only one inlet is
            // drawn on it, that stands for both.
            if *on == [true; 2] && self.input_cords.iter().filter(|c| c.device == *device).count() < 2 {
                return true;
            }
            let mut others = self.input_cords.iter().filter(|c| c.device == *device);
            return others.any(|c| c.supply.as_ref() != Some(supply) && c.plug.is_some());
        }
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
            // What trips with one feed may hang on the other alone, and that is the worse.
            let first = a.entry(device).or_insert(reason);
            if first.gives_out() {
                *first = reason;
            }
        }
        a
    }

    pub fn is_live(&self, cord: &PowerCord) -> bool {
        self.strips.is_empty() || cord.plug.is_some()
    }

    /// Whether a cord is in a transfer switch or in something behind one, and so on both feeds.
    pub fn is_switched(&self, cord: &PowerCord) -> bool {
        cord.plug.as_ref().is_some_and(|plug| self.kept.contains(&plug.strip))
    }

    /// Whether a source stays on when either feed fails.
    pub fn is_kept(&self, source: &Id) -> bool {
        self.kept.contains(source)
    }

    /// The feed a cord is on, for a list: "A", or "A and B" behind a transfer switch.
    pub fn feed_label(&self, cord: &PowerCord) -> String {
        if self.is_switched(cord) { BOTH_FEEDS.into() } else { cord.feed.to_string() }
    }

    /// Every strip, and every transfer switch after them.
    pub fn strips_and_switches(&self) -> impl Iterator<Item = &StripLoad> {
        self.strips.iter().chain(self.switches.iter().map(|s| &s.strip))
    }

    /// The cords into the inputs of the transfer switches.
    pub fn into_switches(&self) -> &[PowerCord] {
        &self.input_cords
    }

    /// Whether something in the rack has outlets on a feed.
    pub fn has_strip(&self, feed: Feed) -> bool {
        self.strips.iter().any(|s| s.load.feed == feed)
    }

    /// Whether an input of a transfer switch still finds an outlet on a feed: one behind a transfer
    /// switch is none for it.
    fn has_room(&self, feed: Feed) -> bool {
        let own = self.strips.iter().filter(|s| s.load.feed == feed && !self.is_switched_source(&s.strip));
        own.into_iter().any(|s| s.outlets > s.outlets_used)
    }

    fn is_switched_source(&self, source: &Id) -> bool {
        self.kept.contains(source) || self.inputs.contains_key(source)
    }

    /// Whether a cord has no outlet because its feed has none left.
    pub fn finds_no_outlet(&self, cord: &PowerCord) -> bool {
        if cord.plug.is_some() || !self.has_strip(cord.feed) {
            return false;
        }
        !self.inputs.contains_key(&cord.device)
            || self.short.get(&cord.device).is_some_and(|on| on.contains(&cord.feed))
            || !self.has_room(cord.feed)
    }

    /// The feeds on which a transfer switch waits for an outlet.
    pub fn waits_on(&self, switch: &Id) -> Vec<Feed> {
        let own = self.input_cords.iter().filter(|c| c.device == *switch && self.finds_no_outlet(c));
        let on: BTreeSet<Feed> = own.map(|c| c.feed).collect();
        on.into_iter().collect()
    }

    /// Where a cord is plugged in. The strip is named where its feed has several.
    pub fn outlet_words(&self, cord: &PowerCord) -> Option<String> {
        let plug = self.outlet_for(cord).filter(|p| !p.outlet.is_empty())?;
        let is_switched = self.kept.contains(&plug.strip);
        let mut others = self.strips_and_switches().filter(|s| match self.kept.contains(&s.strip) {
            true => is_switched,
            false => !is_switched && s.load.feed == cord.feed,
        });
        let own = self.strips_and_switches().find(|s| s.strip == plug.strip);
        Some(match own.filter(|own| others.any(|s| s.strip != own.strip)) {
            Some(own) => format!("{} {}", own.name, plug.outlet),
            None => plug.outlet.clone(),
        })
    }

    /// Outlets still free on a feed.
    pub fn free_outlets(&self, feed: Feed) -> usize {
        self.strips
            .iter()
            .filter(|s| s.load.feed == feed)
            .map(|s| s.outlets.saturating_sub(s.outlets_used))
            .sum()
    }

    /// Units with one cord that find no outlet on this feed, as far as the other has one free.
    pub fn could_move(&self, feed: Feed) -> usize {
        if self.strips.is_empty() {
            return 0;
        }
        let one = |cords: &&Vec<usize>| {
            let [cord] = cords.as_slice() else { return false };
            self.cords[*cord].feed == feed && self.cords[*cord].plug.is_none()
        };
        self.by_device.values().filter(one).count().min(self.free_outlets(feed.other()))
    }

    /// The transfer switches of the rack, where all of their outlets are taken.
    pub fn full_switches(&self) -> Option<String> {
        let full = |s: &SwitchLoad| self.is_kept(&s.strip.strip) && s.strip.outlets_used >= s.strip.outlets;
        match self.switches.as_slice() {
            [one] if full(one) => Some(one.strip.name.clone()),
            [_, _, ..] if self.switches.iter().all(full) => Some("a transfer switch".into()),
            _ => None,
        }
    }

    /// The rack's units on a feed and the outlets there for them.
    pub fn coverage(&self, feed: Feed) -> FeedCoverage {
        let strips = self.strips.iter().filter(|s| s.load.feed == feed);
        // An outlet with a strip or a transfer switch in it is none for the gear.
        let own = |s: &StripLoad| {
            let in_it = |c: &&PowerCord| c.plug.as_ref().is_some_and(|p| p.strip == s.strip);
            s.outlets.saturating_sub(s.outlets_used - self.cords.iter().filter(in_it).count())
        };
        let (strips, outlets) = strips.fold((0, 0), |(n, o), s| (n + 1, o + own(s)));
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
        for (switch, _) in self.short.iter().filter(|(_, on)| on.contains(&feed)) {
            cords += 1;
            units.push(switch.clone());
        }
        FeedCoverage { feed, strips, outlets, cords, units }
    }

    /// What one unit does when `failure.failed` goes down. `None` for a unit with
    /// no power cord and for an unrated UPS.
    pub fn fate(&self, device: &Id, failure: &FeedFailure) -> Option<Fate> {
        let today = self.today();
        if !std::ptr::eq(today, self) {
            return today.fate(device, failure);
        }
        if self.stranded.contains(device) {
            let text = "no power even now: what it is plugged into is not in use".into();
            return Some(Fate { text, loses_power: true });
        }
        let (failed, other) = (failure.failed, failure.failed.other());
        let overloaded: Vec<&str> = self
            .ups
            .iter()
            .filter(|u| u.load.feed == other && u.units.iter().any(|id| failure.overloaded.contains_key(id)))
            .flat_map(|u| u.names.iter().map(String::as_str))
            .collect();
        let over = |load: f64, rated: f64| {
            format!("has too much on it already: {} on {}", kilowatts(load), kilowatts(rated))
        };
        let fail = |text: String| Some(Fate { text, loses_power: true });
        let hold = |text: String| Some(Fate { text, loses_power: false });

        if let Some(ups) = self.ups.iter().find(|u| u.units.contains(device)) {
            let Load { feed, failover, .. } = ups.load;
            let rated = ups.load.rated.unwrap_or(0.);
            if feed == failed && self.is_kept(device) {
                return hold(format!("goes on from feed {other}"));
            }
            if feed == failed {
                return hold("goes down with it".into());
            }
            let shared = match ups.units.len() - 1 {
                0 => String::new(),
                1 => " with 1 other UPS".into(),
                n => format!(" with {n} other UPS units"),
            };
            return if !overloaded.is_empty() {
                fail(format!("overloads: {} on {}{shared}", kilowatts(failover), kilowatts(rated)))
            } else if ups.load.gives_out() {
                hold(over(failover, rated) + &shared)
            } else {
                hold(format!("holds {} ({}){shared}", kilowatts(failover), percent(failover, rated)))
            };
        }
        if let Some(strip) = self.strips.iter().find(|s| s.strip == *device) {
            let failover = strip.load.failover;
            if strip.load.feed == failed && !self.is_kept(device) {
                // A strip has the one feed. A transfer switch is there to stay on.
                let why = match failure.dark.get(device) {
                    Some(DarkReason::NoOutlet) => format!(": no free outlet on feed {other}"),
                    Some(DarkReason::NoStrip) => format!(": no PDU on feed {other}"),
                    _ => String::new(),
                };
                let loses_power = self.inputs.contains_key(device);
                return Some(Fate { text: format!("goes down with it{why}"), loses_power });
            }
            if !overloaded.is_empty() {
                return fail(format!("goes down: {}", overloads(&overloaded)));
            }
            return match strip.load.rated {
                None => hold(format!("carries {}; add a rating to check it", kilowatts(failover))),
                Some(rated) if failure.tripped.contains_key(device) => {
                    fail(format!("trips: {} on {}", kilowatts(failover), kilowatts(rated)))
                }
                Some(rated) if failover > rated => hold(over(failover, rated)),
                Some(rated) => hold(format!("holds {} ({})", kilowatts(failover), percent(failover, rated))),
            };
        }

        if let Some(switch) = self.switches.iter().find(|s| s.strip.strip == *device) {
            let load = switch.when_fails[failed as usize];
            if self.dead.contains(device) {
                let why = if self.waits_on(device).is_empty() { "" } else { ": no free outlet" };
                return fail(format!("has no power now either{why}"));
            }
            let is_taken = failure.dark.get(device) == Some(&DarkReason::StripTrips);
            if failure.dead_sources.contains(device) && overloaded.is_empty() && !is_taken {
                let loses_power = failure.dark.contains_key(device);
                return Some(Fate { text: "goes down with it".into(), loses_power });
            }
            if !overloaded.is_empty() {
                return fail(format!("goes down: {}", overloads(&overloaded)));
            }
            if failure.dark.contains_key(device) && !failure.tripped.contains_key(device) {
                return fail("goes down: what it is plugged into trips".into());
            }
            return match switch.strip.load.rated {
                None => hold(format!("goes on from feed {other} with {}", kilowatts(load))),
                Some(rated) if failure.tripped.contains_key(device) => {
                    fail(format!("trips: {} on {}", kilowatts(load), kilowatts(rated)))
                }
                Some(rated) if load > rated => hold(over(load, rated)),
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
        if failure.unknown.contains(device) {
            return Some(Fate {
                text: "not known until a power strip is in the rack".into(),
                loses_power: false,
            });
        }
        let Some(reason) = failure.dark.get(device) else {
            return hold(strip.map_or("stays up".into(), |s| format!("stays up on {}", s.name)));
        };
        fail(match reason {
            DarkReason::Unpowered => "no power even now: none of its cords reaches an outlet".into(),
            DarkReason::OneFeed => format!("loses power: all its cords are on feed {failed}"),
            DarkReason::OneInput => format!("loses power: its only input is on feed {failed}"),
            DarkReason::SingleCorded => format!("loses power: its only cord is on feed {failed}"),
            DarkReason::TooFewSupplies => {
                let needed = self.needs.get(device).copied().unwrap_or(1);
                format!("loses power: it needs {needed} supplies, and fewer are left on feed {other}")
            }
            DarkReason::NoStrip => format!("loses power: no PDU on feed {other}"),
            DarkReason::NoOutlet => format!("loses power: no free outlet on feed {other}"),
            DarkReason::UpsOverload => format!("loses power: {}", overloads(&overloaded)),
            DarkReason::StripTrips => match strip {
                Some(s) if !failure.tripped.contains_key(&s.strip) => {
                    format!("loses power: what {} is plugged into trips", s.name)
                }
                strip => format!("loses power: {} trips", strip.map_or("its strip", |s| s.name.as_str())),
            },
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
    /// A transfer switch with nothing in its other input.
    OneInput,
    /// Some of its supplies are left, and it needs more.
    TooFewSupplies,
    NoStrip,
    NoOutlet,
    UpsOverload,
    StripTrips,
    /// It has none now either, so the failure changes nothing for it.
    Unpowered,
}

impl DarkReason {
    /// Whether something gives out under the load, and not that the unit has no other way to power.
    pub fn gives_out(self) -> bool {
        matches!(self, Self::UpsOverload | Self::StripTrips)
    }
}

/// What one unit does when a feed fails, for its power details.
#[derive(Clone, Debug, PartialEq)]
pub struct Fate {
    pub text: String,
    pub loses_power: bool,
}

/// Strips, UPS units and gear with a cord that the power goes by as if they were in use, and that are
/// only planned or out of use.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NotInUse {
    planned: BTreeSet<Id>,
    out: BTreeSet<Id>,
}

fn not_yet_or_no_more(device: &Device) -> bool {
    matches!(device.status, Some(Lifecycle::Planned | Lifecycle::Decommissioned))
}

impl NotInUse {
    fn add(&mut self, device: &Device) {
        match device.status {
            Some(Lifecycle::Planned) => self.planned.insert(device.id.clone()),
            Some(Lifecycle::Decommissioned) => self.out.insert(device.id.clone()),
            _ => return,
        };
    }

    /// Takes in what another rack goes by. What both go by counts once.
    pub fn join(&mut self, other: &Self) {
        self.planned.extend(other.planned.iter().cloned());
        self.out.extend(other.out.iter().cloned());
    }

    /// How many, and in which way they are not in use.
    fn who(&self) -> Option<String> {
        Some(match (self.planned.len(), self.out.len()) {
            (0, 0) => return None,
            (1, 0) => "1 planned device".to_owned(),
            (n, 0) => format!("{n} planned devices"),
            (0, 1) => "1 device that is out of use".to_owned(),
            (0, n) => format!("{n} devices that are out of use"),
            (a, b) => format!("{} devices that are planned or out of use", a + b),
        })
    }

    fn is_one(&self) -> bool {
        self.planned.len() + self.out.len() == 1
    }

    /// What to say beside loads that count it. Nothing where all is in use.
    pub fn words(&self) -> Option<String> {
        let (count, as_if) = if self.is_one() { ("counts", "it were") } else { ("count", "they were") };
        Some(format!("{} {count} here as if {as_if} in use.", self.who()?))
    }

    /// What to say beside the test of a feed, which leaves it out.
    fn words_left_out(&self) -> Option<String> {
        Some(format!("{} {} not counted.", self.who()?, if self.is_one() { "is" } else { "are" }))
    }
}

/// What happens when a feed fails.
///
/// Every cord on it dies and each unit with two cords moves its whole draw to
/// the other. What is in a transfer switch goes on from the other as well. A strip that cannot carry
/// that trips, and a UPS that cannot takes its whole feed down. Sources without a rating never give out.
#[derive(Clone, Debug, PartialEq)]
pub struct FeedFailure {
    pub failed: Feed,
    pub dark: BTreeMap<Id, DarkReason>,
    pub up: BTreeSet<Id>,
    /// Gear in racks where no strip is drawn: nobody can say whether it goes on.
    pub unknown: BTreeSet<Id>,
    /// Sources that go down: the failed feed's own, and strips behind an
    /// overloaded UPS.
    pub dead_sources: BTreeSet<Id>,
    /// Strips that trip, with their names.
    pub tripped: BTreeMap<Id, String>,
    /// UPS units that overload, with their names.
    pub overloaded: BTreeMap<Id, String>,
    /// What it counts as if it were in use, in racks where nothing else is.
    pub counted: NotInUse,
    /// What is not in use and not counted.
    pub left_out: NotInUse,
}

impl FeedFailure {
    pub fn new<'p>(failed: Feed, racks: impl IntoIterator<Item = &'p RackPower>) -> Self {
        let mut out = Self {
            failed,
            dark: BTreeMap::new(),
            up: BTreeSet::new(),
            unknown: BTreeSet::new(),
            dead_sources: BTreeSet::new(),
            tripped: BTreeMap::new(),
            overloaded: BTreeMap::new(),
            counted: NotInUse::default(),
            left_out: NotInUse::default(),
        };
        for rack in racks {
            out.add(rack);
        }
        out
    }

    /// What to say beside the answer of what is not in use. Nothing where all is.
    pub fn not_in_use(&self) -> Option<String> {
        let words = [self.left_out.words_left_out(), self.counted.words()];
        let words: Vec<String> = words.into_iter().flatten().collect();
        (!words.is_empty()).then(|| words.join(" "))
    }

    fn add(&mut self, power: &RackPower) {
        let today = power.today();
        match std::ptr::eq(today, power) {
            true => self.counted.join(&power.not_in_use),
            false => self.left_out.join(&power.not_in_use),
        }
        self.add_one(today);
        self.dark.extend(today.stranded.iter().map(|id| (id.clone(), DarkReason::Unpowered)));
    }

    fn add_one(&mut self, power: &RackPower) {
        let failed = self.failed;
        // With nothing on the feed its failure changes nothing. A strip that has too much on it then has
        // it today already, and that is said of the strip.
        let is_felt = power.has_load_on(failed);
        let mut ups_down = false;
        for ups in &power.ups {
            if ups.load.feed == failed {
                self.dead_sources.extend(ups.units.iter().filter(|id| !power.is_kept(id)).cloned());
            } else if is_felt && ups.load.gives_out() {
                ups_down = true;
                self.overloaded.extend(ups.units.iter().cloned().zip(ups.names.iter().cloned()));
            }
        }
        for strip in power.strips.iter().filter(|s| !s.is_ups || s.load.feed == failed) {
            if strip.load.feed == failed && !power.is_kept(&strip.strip) || ups_down {
                self.dead_sources.insert(strip.strip.clone());
            } else if is_felt && strip.load.gives_out() {
                self.tripped.insert(strip.strip.clone(), strip.name.clone());
            }
        }
        for switch in &power.switches {
            let (id, name) = (&switch.strip.strip, &switch.strip.name);
            let on = power.inputs.get(id).map_or([true; 2], |(_, on)| *on);
            let holds = power.is_kept(id) || on[failed.other() as usize];
            if ups_down || !holds {
                self.dead_sources.insert(id.clone());
            } else if is_felt && switch.gives_out(failed) {
                self.tripped.insert(id.clone(), name.clone());
            }
        }
        // What trips takes with it what is plugged into it, such as a transfer switch that has gone
        // over to it.
        let mut taken: BTreeSet<Id> = BTreeSet::new();
        loop {
            let is_off = |id: &Id| {
                self.tripped.contains_key(id) || self.dead_sources.contains(id) || taken.contains(id)
            };
            let next: Vec<Id> = power
                .fed_by
                .iter()
                .filter(|(id, into)| !is_off(id) && into.iter().all(is_off))
                .map(|(id, _)| id.clone())
                .collect();
            if next.is_empty() {
                break;
            }
            taken.extend(next);
        }
        let other_has_strip = power.strips.iter().any(|s| s.load.feed != failed);
        for (device, cords) in &power.by_device {
            let cords = || cords.iter().map(|i| &power.cords[*i]);
            let survivors = || cords().filter(|c| c.feed != failed || power.is_switched(c));
            let needed = power.needs.get(device).copied().unwrap_or(1);
            let gives_out = |id: &Id| self.tripped.contains_key(id) || taken.contains(id);
            let trips = |c: &&PowerCord| c.plug.as_ref().is_some_and(|p| gives_out(&p.strip));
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
            // With no strip to be in, a cord is on a feed by its setting alone. Whether that feed is
            // all it has is for the strip to say, unless its cords are drawn into something.
            let guessed = power.is_open() && cords().any(|c| c.plug.is_none());
            let by_feed = |reason: &DarkReason| {
                use DarkReason::*;
                matches!(reason, SingleCorded | OneFeed | TooFewSupplies | NoStrip | NoOutlet)
            };
            match reason.filter(|reason| !guessed || !by_feed(reason)) {
                Some(reason) => {
                    self.dark.insert(device.clone(), reason);
                }
                None if power.is_open() => {
                    self.unknown.insert(device.clone());
                }
                None => {
                    self.up.insert(device.clone());
                }
            }
        }
        // A transfer switch is there to stay on, so it is counted with the gear, whichever way it goes.
        for (switch, (_, on)) in &power.inputs {
            let other = failed.other();
            let reason = if power.dead.contains(switch) {
                DarkReason::Unpowered
            } else if on[other as usize] || !on[failed as usize] {
                if ups_down {
                    DarkReason::UpsOverload
                } else if self.tripped.contains_key(switch) || taken.contains(switch) {
                    DarkReason::StripTrips
                } else {
                    self.up.insert(switch.clone());
                    continue;
                }
            } else if !power.has_strip(other) {
                DarkReason::NoStrip
            } else if power.waits_on(switch).contains(&other) {
                DarkReason::NoOutlet
            } else {
                DarkReason::OneInput
            };
            self.dark.insert(switch.clone(), reason);
        }
        self.dead_sources.extend(taken);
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
        let (up, unknown) = (self.up.len(), self.unknown.len());

        let mut text = format!("If feed {} fails: ", self.failed);
        if lost > 0 {
            let reasons: Vec<String> = counts
                .iter()
                .map(|(reason, n)| match reason {
                    DarkReason::SingleCorded => format!("{n} single-corded"),
                    DarkReason::OneFeed => format!("{n} with all cords on feed {}", self.failed),
                    DarkReason::OneInput => format!("{n} with one input"),
                    DarkReason::TooFewSupplies => format!("{n} left with too few supplies"),
                    DarkReason::NoStrip => format!("{n} no PDU on feed {}", self.failed.other()),
                    DarkReason::NoOutlet => format!("{n} no free outlet"),
                    DarkReason::UpsOverload => format!("{n} on an overloaded UPS"),
                    DarkReason::StripTrips | DarkReason::Unpowered => format!("{n} on a tripped strip"),
                })
                .collect();
            text += &format!("{} lose{} power ({})", plural(lost, "unit"), s(lost), reasons.join(", "));
        } else if unknown > 0 {
            // Not that nothing goes dark, for that is what nobody can say.
            match up {
                0 => text += "nobody can say yet",
                n => text += &format!("{} stay{} up", plural(n, "unit"), s(n)),
            }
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
        if unknown > 0 {
            let (is, their) = if unknown == 1 { ("is", "its") } else { ("are", "their") };
            text += &format!(
                " · {} {is} not known, because no power strip is in {their} rack",
                plural(unknown, "unit")
            );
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
pub fn plan_balance(gear: &[&Device], power: &RackPower) -> BalancePlan {
    let mut load = power.balance(gear).normal;
    // What each feed carries once the other fails.
    let mut failover = Feed::BOTH.map(|feed| {
        let on_feed = gear.iter().filter(|d| needs_power_cord(d) && feeds_of(d).contains(&feed));
        on_feed.map(|d| figure(d.watts)).sum::<f64>() + 0.
    });
    let mut units: Vec<(&Device, f64, Feed)> = gear
        .iter()
        .filter(|d| needs_power_cord(d) && feeds_of(d).len() == 1)
        // In a transfer switch it is on both, and a cord that is drawn stays where it is.
        .filter(|d| !power.cords_of(&d.id).any(|c| c.drawn || power.is_switched(c)))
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
    let (fleet, leads) = (Fleet::new(document), leads(document));
    let plan = |r: &&Rack| {
        let gear = fleet.gear_in(r.id.as_str());
        plan_balance(gear, &RackPower::with_leads(r, gear, &leads)).moves
    };
    let moves: Vec<_> = fleet.racks().iter().flat_map(plan).collect();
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

    /// The test of a feed goes by what is planned or out of use as if it were there, and says so.
    #[test]
    fn what_is_not_in_use_is_said_beside_the_test_of_a_feed() {
        use Lifecycle::{Active, Decommissioned, Maintenance, Planned};
        let gear = |statuses: [Option<Lifecycle>; 3]| {
            let mut gear = vec![small_strip("a", A, 4), small_strip("b", B, 4), server("s", 3, 50., Both)];
            // Nothing goes by a panel or by a UPS that carries no feed.
            gear.push(Device { status: Some(Planned), ..racked("panel", PatchPanel, 5, 1) });
            gear.push(Device { status: Some(Planned), ..racked("loose", Ups, 7, 2) });
            gear.iter_mut().zip(statuses).for_each(|(d, status)| d.status = status);
            gear
        };
        for (statuses, want) in [
            ([None, Some(Active), Some(Maintenance)], None),
            ([None, Some(Planned), None], Some("1 planned device counts here as if it were in use.")),
            (
                [None, Some(Planned), Some(Planned)],
                Some("2 planned devices count here as if they were in use."),
            ),
            (
                [None, Some(Decommissioned), None],
                Some("1 device that is out of use counts here as if it were in use."),
            ),
            (
                [Some(Decommissioned), Some(Decommissioned), None],
                Some("2 devices that are out of use count here as if they were in use."),
            ),
            (
                [Some(Decommissioned), Some(Planned), None],
                Some("2 devices that are planned or out of use count here as if they were in use."),
            ),
        ] {
            let gear = gear(statuses);
            for feed in Feed::BOTH {
                let failure = fails(&gear, feed);
                assert_eq!(failure.not_in_use().as_deref(), want);
                assert_eq!(
                    failure.summary(),
                    format!("If feed {feed} fails: nothing loses power (1 unit stays up)")
                );
            }
        }
        // Both feeds and every rack go by the same strip, and it counts once.
        let gear = gear([None, Some(Planned), None]);
        let one = power(&gear);
        let words = FeedFailure::new(Feed::A, [&one, &one]).not_in_use();
        assert_eq!(words.as_deref(), Some("1 planned device counts here as if it were in use."));
    }

    /// What is not there yet, or no more, keeps nothing on, and takes no outlet from what is there.
    #[test]
    fn the_test_of_a_feed_goes_by_what_is_in_use() {
        use Lifecycle::{Decommissioned, Planned};
        let with = |status, d: Device| Device { status: Some(status), ..d };
        let told = |gear: Vec<Device>| {
            let work = crate::analyse(&testing::document([rack("r1", 12)], gear, []), Default::default());
            let dark = work
                .failures
                .each_ref()
                .map(|f| f.dark.iter().map(|(id, why)| (id.to_string(), *why)).collect::<Vec<_>>());
            let said = work.suggestions.iter().any(|s| s.title.contains("not in use"));
            (dark, work.failures[0].not_in_use(), said)
        };
        // Both feeds seem to be there, and one of them is only planned.
        for status in [Planned, Decommissioned] {
            let (dark, words, said) = told(vec![
                small_strip("a", A, 4),
                with(status, small_strip("b", B, 4)),
                server("s", 3, 50., Both),
            ]);
            assert_eq!(dark, [vec![("s".into(), DarkReason::NoStrip)], vec![]]);
            assert!(words.unwrap().ends_with(" is not counted.") && said);
        }
        // The last outlet is for what is in use, wherever it stands.
        let one = |status| {
            told(vec![
                small_strip("a", A, 1),
                with(status, server("new", 9, 50., A)),
                server("old", 3, 50., A),
            ])
        };
        let (dark, words, said) = one(Planned);
        assert_eq!(dark, [vec![("old".into(), DarkReason::SingleCorded)], vec![]]);
        assert_eq!(words.as_deref(), Some("1 planned device is not counted."));
        assert!(!said, "it has its outlet");
        // A rack of which nothing is in use yet is tested as it will be.
        let (dark, words, _) =
            told(vec![with(Planned, small_strip("a", A, 4)), with(Planned, server("s", 3, 50., A))]);
        assert_eq!(dark[0], [("s".into(), DarkReason::SingleCorded)]);
        assert_eq!(words.as_deref(), Some("2 planned devices count here as if they were in use."));
    }

    /// A cord that somebody has drawn stays where it is, also in a strip that is out of use.
    #[test]
    fn gear_in_a_strip_that_is_not_in_use_has_no_power() {
        let inlet =
            Interface { part_id: Some("one".into()), kind: Some("C14 inlet".into()), ..testing::port("in") };
        let supply = DevicePart { id: "one".into(), ..DevicePart::new(PartKind::Supply) };
        let s = Device { parts: vec![supply], interfaces: vec![inlet], ..server("s", 3, 50., A) };
        let old = Device { status: Some(Lifecycle::Decommissioned), ..small_strip("old", A, 4) };
        let cord = testing::cable("c", ("s", "in"), ("old", "old-o1"));
        let document = testing::document([rack("r1", 12)], [small_strip("a", A, 4), old, s], [cord]);
        let work = crate::analyse(&document, Default::default());
        let report = work.rack("r1").unwrap();
        for failure in &work.failures {
            assert_eq!(failure.dark.get("s"), Some(&DarkReason::Unpowered));
            assert!(report.power.fate(&"s".into(), failure).unwrap().text.starts_with("no power even now"));
        }
        assert_eq!(crate::analysis::without_power(&document), ["s".into()]);
        assert!(report.health.biggest_risk().contains("no power"), "{:?}", report.health);
    }

    /// A cord to a strip in another rack makes the answer go by that strip, and by what it is in.
    #[test]
    fn a_strip_of_another_rack_counts_where_a_cord_goes_to_it() {
        let inlet = |id: &str, part: &str| Interface {
            part_id: Some(part.into()),
            kind: Some("C14 inlet".into()),
            ..testing::port(id)
        };
        let supply = |id: &str| DevicePart { id: id.into(), ..DevicePart::new(PartKind::Supply) };
        let mut s = server("s", 3, 50., B);
        (s.parts, s.interfaces) = (vec![supply("one")], vec![inlet("in", "one")]);
        let there = |d: Device| Device { rack_id: Some("r2".into()), ..d };
        let mut far = there(small_strip("far", B, 4));
        far.interfaces.push(Interface { kind: Some("C14 inlet".into()), ..testing::port("far-in") });
        let mut battery = there(ups("battery", B, 500.));
        battery.interfaces = vec![Interface { kind: Some("C13 outlet".into()), ..testing::port("out") }];
        battery.status = Some(Lifecycle::Decommissioned);
        far.status = Some(Lifecycle::Planned);
        let other = Device { status: Some(Lifecycle::Planned), ..there(server("other", 6, 50., A)) };
        let document = |cables: Vec<nexmap_model::RackCable>| {
            let gear = [small_strip("a", A, 4), s.clone(), far.clone(), battery.clone(), other.clone()];
            testing::document([rack("r1", 12), rack("r2", 12)], gear, cables)
        };
        let words = |document: &Document| {
            let work = crate::analyse(document, Default::default());
            ["r1", "r2"].map(|id| work.rack(id).unwrap().power.not_in_use.words())
        };
        let alone = document(Vec::new());
        assert_eq!(words(&alone)[0], None);
        let cord = testing::cable("c", ("s", "in"), ("far", "far-o1"));
        let one = words(&document(vec![cord.clone()]));
        assert_eq!(one[0].as_deref(), Some("1 planned device counts here as if it were in use."));
        let both = words(&document(vec![cord, testing::cable("d", ("far", "far-in"), ("battery", "out"))]));
        assert_eq!(
            both[0].as_deref(),
            Some("2 devices that are planned or out of use count here as if they were in use.")
        );
        assert!(both[1].as_ref().unwrap().starts_with("3 devices"), "{both:?}");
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
        // The switch is one of those that stay up, as it would be one of those that go dark.
        assert_eq!(fails(&gear, Feed::A).summary(), "If feed A fails: nothing loses power (4 units stay up)");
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
        let mut gear = vec![strip("pa", A), strip("pb", B), server("s", 3, 900., A), server("t", 4, 900., B)];
        gear.push(rated(switch("ats", 8), 10., 200.));
        let fine = power(&gear);
        assert_eq!((fine.switches[0].strip.load.normal, fine.switches[0].when_fails), (1800., [1800.; 2]));
        assert!(fails(&gear, Feed::A).dark.is_empty());
        // The strips it hangs on have its load, first the one and then the other.
        let on = |s: &StripLoad| (s.load.normal, s.load.failover);
        assert_eq!(fine.strips.iter().map(on).collect::<Vec<_>>(), [(1800., 1800.), (0., 1800.)]);
        gear.push(server("u", 5, 900., A));
        assert_eq!(
            fails(&gear, Feed::B).summary(),
            "If feed B fails: 4 units lose power (4 on a tripped strip) · ats trips"
        );
        // What backs the feed that is left carries all of it.
        gear.pop();
        gear.push(ups("ub", B, 2000.));
        assert_eq!(power(&gear).ups[0].load.failover, 1800.);
        assert!(fails(&gear, Feed::A).dark.is_empty());
        gear.pop();
        gear.push(ups("ub", B, 1000.));
        let failure = fails(&gear, Feed::A);
        assert_eq!(dark(&failure), ["ats", "s", "t"].map(|id| (id, DarkReason::UpsOverload)));
        assert!(failure.dead_sources.contains("ats") && fails(&gear, Feed::B).dark.is_empty());
    }

    /// The switch goes over to the other strip, and that is then too weak for all of it.
    #[test]
    fn a_strip_that_trips_takes_the_transfer_switch_in_it_along() {
        let gear = vec![
            strip("pa", A),
            rated(strip("pb", B), 5., 200.),
            server("s", 3, 900., A),
            server("t", 4, 900., B),
            switch("ats", 8),
        ];
        let failure = fails(&gear, Feed::A);
        assert_eq!(dark(&failure), ["ats", "s", "t"].map(|id| (id, DarkReason::StripTrips)));
        assert_eq!(fate(&gear, "s", Feed::A).unwrap(), "loses power: what ats is plugged into trips");
        assert_eq!(fate(&gear, "ats", Feed::A).unwrap(), "goes down: what it is plugged into trips");
        assert!(failure.summary().ends_with("(3 on a tripped strip) · pb trips"), "{}", failure.summary());
        // The other way round the strong one has it all.
        assert!(fails(&gear, Feed::B).dark.is_empty());
    }

    /// Nobody said the feed of the UPS, and its transfer switch has only feed B.
    #[test]
    fn a_ups_that_says_no_feed_is_on_that_of_its_transfer_switch() {
        let text = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../advice/tests/power/atsups.nexmap"))
            .unwrap();
        let mut document = nexmap_model::load(&text).unwrap().document;
        let pa = document.devices.iter().find(|d| d.name == "PA").unwrap().id.clone();
        document.devices.retain(|d| d.id != pa);
        document.rack_cables.retain(|c| c.a_end.device_id != pa && c.b_end.device_id != pa);
        let dark = |feed: Feed| {
            let failures = crate::analyse(&document, Default::default()).failures;
            let lost = failures.into_iter().find(|f| f.failed == feed).unwrap().dark;
            lost.iter().map(|d| format!("{d:?}")).collect::<Vec<_>>()
        };
        assert_eq!(dark(Feed::A), Vec::<String>::new());
        assert_eq!(dark(Feed::B).len(), 4, "{:?}", dark(Feed::B));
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

    /// A rack with units on one feed, and cords from outlets to inlets: "pa ats" for one from the
    /// strip into the switch.
    fn cabled(gear: &[Device], cords: &[&str]) -> Document {
        let mut document = Document::new("d");
        document.racks.insert(rack("r1", 12));
        let with_inlets = |d: &Device| {
            let mut d = d.clone();
            for n in 1..=2 {
                let part: Id = format!("psu{n}").as_str().into();
                let kind = Some("C14 inlet".into());
                let port = Interface::new(format!("PSU {n}"));
                d.interfaces.push(Interface { part_id: Some(part.clone()), kind, ..port });
                d.parts.push(DevicePart { id: part, ..DevicePart::new(PartKind::Supply) });
                if d.power_feed != Some(Both) && !is_transfer_switch(&d) {
                    break;
                }
            }
            d
        };
        document.devices.extend(gear.iter().map(with_inlets));
        for cord in cords {
            let (from, to) = cord.split_once(' ').unwrap();
            let used: Vec<nexmap_model::PortRef> =
                document.rack_cables.iter().flat_map(|c| [c.a_end.clone(), c.b_end.clone()]).collect();
            let free = |id: &str, outlet: bool| {
                let device = document.devices.get(id).unwrap();
                let ports = device.interfaces.iter().filter(|p| is_outlet(device, p) == outlet);
                let mut ends =
                    ports.map(|p| nexmap_model::PortRef { device_id: id.into(), iface_id: p.id.clone() });
                ends.find(|end| !used.contains(end)).unwrap()
            };
            let (a, b) = (free(from, true), free(to, false));
            document.rack_cables.insert(nexmap_model::RackCable::new(a, b, "#000"));
        }
        document
    }
    fn judged(document: &Document) -> RackPower {
        let gear: Vec<&Device> = document.devices.iter().collect();
        RackPower::with_leads(document.racks.at(0).unwrap(), &gear, &leads(document))
    }

    /// It has two inputs, and only those count that something feeds.
    #[test]
    fn a_transfer_switch_is_on_the_feeds_of_its_inputs() {
        let ats = |ru| Device { ru: Some(ru), power_feed: Some(Both), ..switch("ats", 8) };
        let gear = [strip("pa", A), strip("pb", B), ats(12), server("s", 3, 100., A)];
        let feeds = |gear: &[Device], cords: &[&str]| {
            let power = judged(&cabled(gear, cords));
            let dark = Feed::BOTH.map(|f| !FeedFailure::new(f, [&power]).dark.is_empty());
            (power.inputs[&Id::from("ats")].1, dark, power.weighed)
        };
        // Nobody has drawn its cords, so it is in what there is.
        assert_eq!(feeds(&gear, &["ats s"]), ([true, true], [false, false], true));
        assert_eq!(feeds(&gear, &["ats s", "pa ats", "pb ats"]), ([true, true], [false, false], true));
        // One cord, or both in the same place, is one input.
        assert_eq!(feeds(&gear, &["ats s", "pa ats"]), ([true, false], [true, false], true));
        assert_eq!(feeds(&gear, &["ats s", "pb ats"]), ([false, true], [false, true], true));
        // It is there to stay on, and a strip is not.
        let power = judged(&cabled(&gear, &["pa ats"]));
        let of = |id: &str| power.fate(&id.into(), &FeedFailure::new(Feed::A, [&power])).unwrap();
        assert_eq!((of("ats").loses_power, of("pa").loses_power), (true, false));
        assert_eq!(of("ats").text, "goes down with it");
        assert_eq!(feeds(&gear, &["ats s", "pa ats", "pa ats"]), ([true, false], [true, false], true));
        let one = [strip("pa", A), ats(12), server("s", 3, 100., A)];
        assert_eq!(feeds(&one, &["ats s"]), ([true, false], [true, false], true));
        // With no strip at all there is nothing to go by.
        assert_eq!(feeds(&one[1..], &["ats s"]), ([false, false], [false, false], false));
    }

    /// What is in it trips with one feed and has nothing without the other. The second is the
    /// worse, and is said whichever feed that is.
    #[test]
    fn a_switch_that_trips_does_not_hide_that_it_has_one_input() {
        let ats = Device { power_feed: Some(Both), ..rated(switch("ats", 8), 2., 200.) };
        let gear = [strip("pa", A), strip("pb", B), ats, server("s", 3, 900., A), server("t", 5, 100., Both)];
        for (input, own) in [("pa ats", Feed::A), ("pb ats", Feed::B)] {
            let power = judged(&cabled(&gear, &["ats s", input]));
            let trips = FeedFailure::new(own.other(), [&power]);
            let tripped = [("ats", DarkReason::StripTrips), ("s", DarkReason::StripTrips)];
            assert_eq!(dark(&trips), tripped, "{input}");
            // With nothing on that feed nothing changes there. The switch has too much on it already.
            let alone = judged(&cabled(&gear[..4], &["ats s", input]));
            let calm = FeedFailure::new(own.other(), [&alone]);
            assert_eq!(dark(&calm), [], "{input}");
            let said = alone.fate(&"ats".into(), &calm).unwrap();
            assert!(!said.loses_power && said.text.starts_with("has too much on it already"), "{said:?}");
            let of = [("ats", DarkReason::OneInput), ("s", DarkReason::SingleCorded)];
            assert_eq!(power.at_risk(), of.map(|(id, reason)| (id.into(), reason)).into(), "{input}");
        }
    }

    #[test]
    fn what_a_transfer_switch_keeps_on_stays_on_behind_a_ups_and_a_strip() {
        for (feed, output) in [(None, None), (Some(A), Some(900.)), (Some(B), Some(900.))] {
            let battery = Device { power_feed: feed, rated_watts: output, ..racked("u", Ups, 1, 2) };
            let outlets = (1..=4).map(|i| Interface::new(format!("C13-{i}"))).collect();
            let battery = Device { interfaces: outlets, ..battery };
            let gear = [strip("pa", A), strip("pb", B), switch("ats", 8), battery, server("s", 3, 100., A)];
            let power = judged(&cabled(&gear, &["ats u", "u s"]));
            for feed in Feed::BOTH {
                let failure = FeedFailure::new(feed, [&power]);
                assert!(failure.dark.is_empty() && failure.dead_sources.len() == 1, "{feed} {failure:?}");
            }
            assert_eq!(power.switches[0].when_fails, [100.; 2]);
        }
        let mut gear = vec![strip("pa", A), strip("pb", B), switch("ats", 8), server("s", 3, 100., A)];
        gear.push(Device { bay: Some(nexmap_model::Bay::Left), ..small_strip("pc", A, 4) });
        let power = judged(&cabled(&gear, &["ats pc", "pc s"]));
        assert!(power.at_risk().is_empty());
        assert_eq!(power.strips.iter().map(|s| s.load.normal).sum::<f64>(), 200., "pc, and pa behind it");
        // Behind one with one input only, it is on that.
        let power = judged(&cabled(&gear, &["pa ats", "ats pc", "pc s"]));
        let of = [("ats".into(), DarkReason::OneInput), ("s".into(), DarkReason::SingleCorded)];
        assert_eq!(power.at_risk(), of.into());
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
                let got = quick.take_nearest(aim, Connector::Unknown);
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
    fn in_a_rack_with_no_strip_drawn_nobody_can_say() {
        let gear = [server("s", 3, 0., Both), racked("t", Server, 5, 1)];
        let failure = fails(&gear, Feed::A);
        assert!(failure.dark.is_empty(), "nor of what has a single cord");
        for unit in ["s", "t"] {
            assert_eq!(fate(&gear, unit, Feed::A).unwrap(), "not known until a power strip is in the rack");
        }
        assert_eq!(failure.unknown, ["s".into(), "t".into()].into());
        assert_eq!(
            failure.summary(),
            "If feed A fails: nobody can say yet · 2 units are not known, because no power strip is in their rack"
        );
        assert_eq!(
            fails(&[server("s", 1, 0., Both)], Feed::B).summary(),
            "If feed B fails: nobody can say yet · 1 unit is not known, because no power strip is in its rack"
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
        let plan = |gear: &[Device]| plan_balance(&gear.iter().collect::<Vec<_>>(), &power(gear));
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
            plan_balance(&gear.iter().collect::<Vec<_>>(), &power(&gear)).moves.len()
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
        plan_balance(&gear.iter().collect::<Vec<_>>(), &power(&gear));
    }
}
