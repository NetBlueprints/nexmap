//! One score for a rack, out of 100, and what weighs on it most.

use std::collections::BTreeMap;

use nexmap_model::Device;

use crate::{
    budget::RackBudget,
    gear::{Feed, carries_a_feed, figure, is_rack_ups, plural, positive},
    power::{DarkReason, PowerCord, RackPower, StripLoad, percent},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Capacity,
    Redundancy,
    Cabling,
}

impl Part {
    pub fn label(self) -> &'static str {
        match self {
            Self::Capacity => "Capacity",
            Self::Redundancy => "Redundancy",
            Self::Cabling => "Cabling",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Band {
    Good,
    Fair,
    Poor,
}

impl Band {
    pub fn of(score: u8) -> Self {
        match score {
            80.. => Self::Good,
            50..80 => Self::Fair,
            _ => Self::Poor,
        }
    }
}

/// One of the three parts of the score. They weigh the same.
#[derive(Clone, Debug, PartialEq)]
pub struct PartScore {
    pub part: Part,
    /// From 0 to 1.
    pub score: f64,
    pub note: String,
}

impl PartScore {
    /// From 0 to 100. Only a part without any fault has 100.
    pub fn percent(&self) -> u8 {
        whole(self.score)
    }
}

/// Rounds a share to a percentage, and keeps 100 for what is whole.
fn whole(share: f64) -> u8 {
    let percent = (share.clamp(0., 1.) * 100.).round() as u8;
    if share < 1. { percent.min(99) } else { percent }
}

fn no_power(devices: usize) -> String {
    let has = if devices == 1 { "has" } else { "have" };
    format!("{} {has} no power now.", plural(devices, "device"))
}

/// What there is to say about the cables of a rack.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cables {
    /// Findings about cabling that touch the rack.
    pub findings: usize,
    pub cables: usize,
    /// Those without a length that could be estimated.
    pub unmeasured: usize,
    /// Links of the diagram to gear in the rack, from gear in this one or another.
    pub links: usize,
    /// Those that no cable carries.
    pub uncabled: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Health {
    /// From 0 to 100. `None` where the power of the rack is not drawn yet, and nothing can be
    /// said for it: a rack that loses its last strip has no better score than before.
    pub score: Option<u8>,
    /// Without the redundancy where there is no score.
    pub parts: Vec<PartScore>,
    /// Gear without an asset tag or a model. Good to have on paper, and no risk to a rack, so
    /// it takes nothing off the score.
    pub untagged: usize,
    /// Said where something has no power now.
    pub dark: Option<String>,
    /// Said where a whole feed has no cord yet, and the other one has.
    pub open_feed: Option<String>,
    /// What the power of this rack was not weighed against, because nobody has typed it.
    pub unsure: Option<String>,
}

impl Health {
    pub fn band(&self) -> Option<Band> {
        self.score.map(Band::of)
    }

    /// The note of the weakest part.
    pub fn biggest_risk(&self) -> &str {
        let Some(score) = self.score else { return NOT_WEIGHED };
        if score >= 100 {
            if let Some(open) = &self.open_feed {
                return open;
            }
            return match self.unsure {
                Some(_) => "No risks found. Not everything is known.",
                None => "No risks. This rack is in good shape.",
            };
        }
        // Off already comes before what may happen, and before what is only not written down.
        if let Some(dark) = &self.dark {
            return dark;
        }
        self.parts.iter().min_by(|a, b| a.score.total_cmp(&b.score)).map_or("", |p| &p.note)
    }

    pub fn new(gear: &[&Device], budget: &RackBudget, power: &RackPower, cables: Cables) -> Self {
        let part = |part, (score, note): (f64, String)| PartScore { part, score, note };
        let mut parts = vec![part(Part::Capacity, capacity(budget))];
        // What fails is a question of what is there today.
        let today = power.today();
        let weighed = power.weighed && today.weighed;
        if weighed {
            parts.push(part(Part::Redundancy, redundancy(gear, today)));
        }
        parts.push(part(Part::Cabling, cabling(cables)));
        let faultless = parts.iter().all(|p| p.score >= 1.);
        let score = if faultless { 1. } else { parts.iter().map(|p| p.score).sum::<f64>() / 3. };
        // What is dark takes from the whole, so that every device with power again is seen.
        let dark = power.dark_now().len();
        let score = score * (1. - DARK * (dark as f64 / today.powered().max(dark).max(1) as f64).min(1.));
        Self {
            score: weighed.then(|| whole(score)),
            dark: (dark > 0).then(|| no_power(dark)),
            parts,
            untagged: untagged(gear),
            open_feed: power.undrawn_feed().filter(|_| weighed).map(|(feed, cords)| {
                let count = if cords == 1 {
                    "The one there counts".into()
                } else {
                    format!("All {cords} there count")
                };
                format!("No cord is drawn on feed {feed} yet. {count} as plugged in.")
            }),
            unsure: doubts(gear, power).filter(|_| weighed),
        }
    }
}

/// Said in place of a score.
pub const NOT_WEIGHED: &str = "Not weighed yet: no power strip is in use in this rack.";

/// How much of the score goes when everything in the rack is without power.
const DARK: f64 = 0.5;

fn capacity(budget: &RackBudget) -> (f64, String) {
    let fullness = budget.fullness();
    if budget.over_watts() {
        (0., "Over the power cap.".into())
    } else if budget.over_weight() {
        (0., "Over the weight cap.".into())
    } else if !budget.too_deep.is_empty() {
        let count = budget.too_deep.len();
        (
            0.4,
            format!(
                "{} deeper than the rack.",
                if count == 1 { "1 unit is".into() } else { format!("{count} units are") }
            ),
        )
    } else if !budget.deep_pairs.is_empty() {
        let pairs = plural(budget.deep_pairs.len(), "front and rear pair");
        (0.4, format!("{pairs} too deep to share a unit."))
    } else if fullness > 0.9 {
        let score = (1. - (fullness - 0.9) / 0.1).clamp(0., 1.) * 0.5 + 0.3;
        (score, format!("Only {}U free ({} full).", budget.free(), percent(fullness, 1.)))
    } else {
        (1., "Capacity is healthy.".into())
    }
}

/// The most that gear without power leaves of the redundancy, and also what is left where a strip
/// or a UPS gives out: that is a fault to come, and gear without power is one today.
const BROKEN: f64 = 0.3;

/// How much hangs on one feed alone, for the feed where that is more: a share of the whole load.
/// It falls when gear is moved to the emptier feed, and never when gear loses a cord. It weighs
/// little until most of the rack hangs on one.
fn one_sided(gear: &[&Device], power: &RackPower) -> f64 {
    let (mut alone, mut all) = ([0_f64; 2], 0_f64);
    for device in gear {
        // On the feeds its cords are in, and not on those they were once meant for.
        // A cord without an outlet carries nothing, so its feed is as good as not there. What is dark
        // altogether counts where it was meant to be, as far as there is a strip for that, or it
        // would be a relief.
        let live = power.cords_of(&device.id).any(|c| power.is_live(c));
        let there = power.cords_of(&device.id).any(|c| power.has_strip(c.feed));
        let counts = |c: &PowerCord| if live { power.is_live(c) } else { !there || power.has_strip(c.feed) };
        let cords = |feed| {
            let own = power.cords_of(&device.id).filter(|c| c.feed == feed && counts(c));
            own.count() as f64
        };
        let share = figure(device.watts) / (cords(Feed::A) + cords(Feed::B)).max(1.);
        let [a, b] = [cords(Feed::A) * share, cords(Feed::B) * share];
        all += a + b;
        // A transfer switch is on both.
        if power.cords_of(&device.id).any(|cord| power.is_switched(cord)) {
            continue;
        }
        alone[0] += (a - b).max(0.);
        alone[1] += (b - a).max(0.);
    }
    if all > 0. { (alone[0].max(alone[1]) / all).powi(3) } else { 0. }
}

/// The more is lost, the lower it is. What is lost today weighs more than what a failure takes.
fn redundancy(gear: &[&Device], power: &RackPower) -> (f64, String) {
    let mut reasons: BTreeMap<DarkReason, usize> = BTreeMap::new();
    for reason in power.at_risk().into_values() {
        // One cord or two, it is on one feed all the same.
        let reason = if reason == DarkReason::OneFeed { DarkReason::SingleCorded } else { reason };
        *reasons.entry(reason).or_default() += 1;
    }
    let dark: usize = reasons.values().sum();
    let imbalance = power.balance(gear).imbalance();
    // A transfer switch may be dark beside the gear, and is not counted with it.
    let share = |count: usize| (count as f64 / power.powered().max(1) as f64).min(1.);
    // What a strip or a UPS takes with it when it gives out is weighed as that, further down.
    let given: usize = reasons.iter().filter(|(reason, _)| reason.gives_out()).map(|(_, count)| count).sum();
    let score = (1. - share(dark - given) * 0.7 - one_sided(gear, power) * 0.3).clamp(0., 1.);
    // Gear that found no outlet would be too much for its feed if it had one.
    let score = if power.overbooked { score.min(BROKEN) } else { score };
    if let Some(&none) = reasons.get(&DarkReason::Unpowered) {
        return (score.min(BROKEN * (1. - share(none))), no_power(none));
    }

    // Two cords are no help if what is left cannot carry the load.
    let ups = power.ups.iter().find(|u| u.load.gives_out());
    let strip = power.strips_and_switches().find(|s| s.load.gives_out());
    let gives_out = match (ups, strip) {
        (Some(ups), _) => {
            let verb = if ups.names.len() == 1 { "overloads" } else { "overload" };
            Some(format!("{} {verb} if feed {} fails.", ups.names.join(" + "), ups.load.feed.other()))
        }
        (None, Some(strip)) => {
            Some(format!("{} trips if feed {} fails.", strip.name, strip.load.feed.other()))
        }
        (None, None) => None,
    };
    if let Some(note) = gives_out {
        return (score.min(BROKEN), note);
    }
    // The most of a kind, and of two kinds with as many the one that comes first.
    let most = reasons.iter().rev().max_by_key(|(_, count)| **count);
    let note = match most {
        Some((reason, &count)) => {
            let who = plural(count, "device");
            let (has, needs) = if count == 1 { ("has", "needs") } else { ("have", "need") };
            match reason {
                DarkReason::SingleCorded | DarkReason::OneFeed => match power.full_switches() {
                    Some(switch) => format!("{who} {has} no outlet in {switch}."),
                    None => format!("{who} on one power feed."),
                },
                DarkReason::OneInput if count == 1 => "A transfer switch has power on one input only.".into(),
                DarkReason::OneInput => format!("{count} transfer switches have power on one input only."),
                DarkReason::TooFewSupplies => format!("{who} {needs} more supplies than one feed leaves."),
                DarkReason::NoStrip => format!("{who} {has} no PDU on the other feed."),
                DarkReason::NoOutlet => format!("{who} {has} no free outlet on the other feed."),
                DarkReason::UpsOverload | DarkReason::StripTrips => {
                    format!("{who} would overload the other feed.")
                }
                DarkReason::Unpowered => format!("{who} {has} no power now."),
            }
        }
        None if imbalance >= 0.25 => format!("Feeds A and B are {} out of balance.", percent(imbalance, 1.)),
        None => "Power redundancy looks good.".into(),
    };
    (score, note)
}

/// What cannot be said about the load after a failure. Only where the rest depends on it: gear
/// goes on, on the strips and UPS units of the other feed.
fn unsure(gear: &[&Device], power: &RackPower) -> Option<String> {
    if power.powered() == 0 {
        return None;
    }
    let unrated = |s: &&StripLoad| s.load.rated.is_none() && s.outlets_used > 0;
    let strips = power.strips.iter().filter(|s| !s.is_ups).filter(unrated).count();
    let switches = power.switches.iter().map(|s| &s.strip).filter(unrated).count();
    let unsaid = || gear.iter().filter(|d| is_rack_ups(d) && !carries_a_feed(d));
    if unsaid().next().is_some() {
        let (does, it) = if unsaid().count() == 1 { ("does", "it") } else { ("do", "them") };
        let who = plural(unsaid().count(), "UPS unit");
        // A cord that somebody has drawn into it says where that is, and not what else there is.
        let has = |d: &&Device| power.cords.iter().any(|c| c.plug.as_ref().is_some_and(|p| p.strip == d.id));
        return Some(match unsaid().any(has) {
            true => format!(
                "{who} {does} not say which feed is on {it}, so only what is plugged in there counts as being there."
            ),
            false => format!("{who} {does} not say which feed is on {it}, so nothing counts as being there."),
        });
    }
    let ups = |d: &&&Device| is_rack_ups(d) && !power.ups.iter().any(|u| u.units.contains(&d.id));
    let ups = gear.iter().filter(ups).count();
    let kinds = [(strips, "power strip"), (switches, "transfer switch"), (ups, "UPS unit")];
    let named: Vec<String> = kinds
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(
            |(n, what)| if what.ends_with("ch") && n > 1 { format!("{n} {what}es") } else { plural(n, what) },
        )
        .collect();
    let who = match named.as_slice() {
        [] => None,
        [one] => Some(one.clone()),
        [rest @ .., last] => Some(format!("{} and {last}", rest.join(", "))),
    };
    if let Some(who) = who {
        let (has, holds) =
            if strips + switches + ups == 1 { ("has", "it holds") } else { ("have", "they hold") };
        return Some(format!("{who} {has} no rating, so nobody can say whether {holds} the load."));
    }
    if power.strips.is_empty() && power.switches.is_empty() && power.ups.is_empty() {
        return None;
    }
    let blank = gear.iter().filter(|d| power.cords_of(&d.id).next().is_some());
    match blank.filter(|d| positive(d.watts).is_none()).count() {
        0 => None,
        1 => Some("1 device does not say what it draws, so the load is higher than it seems.".into()),
        n => Some(format!("{n} devices do not say what they draw, so the load is higher than it seems.")),
    }
}

/// All that is not known. Where some cords are drawn, those that are not come first.
fn doubts(gear: &[&Device], power: &RackPower) -> Option<String> {
    let (cords, load) = (undrawn(power), unsure(gear, power));
    match (cords, load) {
        (Some(cords), Some(load)) => Some(format!("{cords} {load}")),
        (cords, load) => load.or(cords),
    }
}

/// Cords that nobody has drawn count as plugged in where the plan has them, and that is said.
fn undrawn(power: &RackPower) -> Option<String> {
    let (drawn, all) = power.drawn;
    match all - drawn {
        0 => None,
        1 if all == 1 => Some("The power cord is not drawn. It counts as plugged in.".into()),
        1 => Some(format!("1 of {all} power cords is not drawn. It counts as plugged in.")),
        n if n == all => Some("No power cord is drawn yet. They count as plugged in.".into()),
        n => Some(format!("{n} of {all} power cords are not drawn. They count as plugged in.")),
    }
}

fn cabling(of: Cables) -> (f64, String) {
    let Cables { findings, cables, unmeasured, links, uncabled } = of;
    let missing = uncabled as f64 / links.max(1) as f64;
    let without = || match uncabled {
        1 => "1 link on this rack has no cabling".into(),
        n => format!("{n} links on this rack have no cabling"),
    };
    if findings > 0 {
        let more = if uncabled > 0 { format!(", and {}", without()) } else { String::new() };
        let score = (1. - findings as f64 * 0.25 - missing).max(0.);
        (score, format!("{} to review{more}.", plural(findings, "cabling issue")))
    } else if uncabled > 0 {
        ((1. - missing).clamp(0., 1.), format!("{}.", without()))
    } else if unmeasured > 0 {
        let share = unmeasured as f64 / cables.max(1) as f64;
        ((1. - share * 0.4).clamp(0., 1.), format!("{} without a length.", plural(unmeasured, "cable")))
    } else {
        (1., "Cabling is clean.".into())
    }
}

fn untagged(gear: &[&Device]) -> usize {
    let filled = |text: &Option<String>| text.as_deref().is_some_and(|t| !t.trim().is_empty());
    let known = |d: &&&Device| filled(&d.asset_tag) && (filled(&d.vendor) || filled(&d.model));
    gear.iter().filter(|d| !known(d)).count()
}

#[cfg(test)]
mod tests {
    use nexmap_model::{Bay, DeviceType::*, Document, PowerFeed, Rack};

    use super::*;
    use crate::{budget::rack_budget, testing::*};

    fn healthy(id: &str, ru: i32) -> Device {
        Device {
            watts: Some(200.),
            power_feed: Some(PowerFeed::Both),
            asset_tag: Some("AST-1".into()),
            model: Some("X".into()),
            ..racked(id, Server, ru, 1)
        }
    }
    /// With a strip on each feed that has room for all, where there is none among the gear.
    fn health(rack: &Rack, gear: &[Device], of: (usize, usize, usize)) -> Health {
        let own = |id, feed| Device {
            rated_amps: Some(900.),
            rated_volts: Some(230.),
            asset_tag: Some("P".into()),
            model: Some("X".into()),
            ..strip(id, feed, 500, rack.ru_height)
        };
        let mut gear = gear.to_vec();
        if gear.iter().all(|d| d.device_type != Ups) {
            gear.extend([own("own a", PowerFeed::A), own("own b", PowerFeed::B)]);
        }
        bare(rack, &gear, of)
    }
    fn bare(rack: &Rack, gear: &[Device], (findings, cables, unmeasured): (usize, usize, usize)) -> Health {
        let gear: Vec<&Device> = gear.iter().collect();
        let (budget, power) = (rack_budget(rack, &gear), RackPower::new(rack, &gear));
        let cables = Cables { findings, cables, unmeasured, ..Default::default() };
        Health::new(&gear, &budget, &power, cables)
    }
    fn r1() -> Rack {
        rack("r1", 42)
    }

    #[test]
    fn a_sound_rack_and_an_empty_one_score_100() {
        let h = health(&r1(), &[healthy("a", 1), healthy("b", 2)], (0, 3, 0));
        assert_eq!((h.score, h.band()), (Some(100), Some(Band::Good)));
        assert_eq!(h.biggest_risk(), "No risks. This rack is in good shape.");
        assert_eq!(health(&r1(), &[], (0, 0, 0)).score, Some(100));
        assert_eq!(
            [95, 80, 79, 50, 49].map(Band::of),
            [Band::Good, Band::Good, Band::Fair, Band::Fair, Band::Poor]
        );
    }

    #[test]
    fn going_over_a_cap_costs_the_whole_of_capacity() {
        let h = health(&Rack { max_watts: Some(100.), ..r1() }, &[healthy("a", 1)], (0, 0, 0));
        assert_eq!((h.parts[0].score, h.score, h.biggest_risk()), (0., Some(67), "Over the power cap."));
    }

    #[test]
    fn a_nearly_full_rack_loses_some_capacity() {
        let h = health(
            &rack("r1", 10),
            &(1..=10).map(|u| healthy(&u.to_string(), u)).collect::<Vec<_>>(),
            (0, 0, 0),
        );
        assert!((h.parts[0].score - 0.3).abs() < 1e-9);
        assert_eq!(h.biggest_risk(), "Only 0U free (100% full).");
    }

    #[test]
    fn a_strip_that_would_trip_is_the_redundancy_risk() {
        let strip = |id: &str, feed| Device {
            rated_amps: Some(10.),
            rated_volts: Some(100.),
            asset_tag: Some("P".into()),
            model: Some("X".into()),
            ..strip(id, feed, 1, 42)
        };
        let gear = [
            strip("PDU A", PowerFeed::A),
            strip("PDU B", PowerFeed::B),
            Device { watts: Some(1500.), ..healthy("s", 5) },
        ];
        let h = health(&r1(), &gear, (0, 0, 0));
        assert_eq!((h.parts[1].score, h.biggest_risk()), (0.3, "PDU A trips if feed B fails."));
    }

    #[test]
    fn one_cord_and_cabling_each_lower_their_own_part_and_a_missing_tag_none() {
        let single = Device { power_feed: None, ..healthy("a", 1) };
        assert_eq!(health(&r1(), &[single], (0, 0, 0)).biggest_risk(), "1 device on one power feed.");
        let bare = Device { asset_tag: None, ..healthy("b", 2) };
        let h = health(&r1(), &[healthy("a", 1), bare], (0, 0, 0));
        assert_eq!((h.score, h.untagged), (Some(100), 1));
        let h = health(&r1(), &[healthy("a", 1)], (2, 5, 5));
        assert_eq!((h.parts[2].score, h.biggest_risk()), (0.5, "2 cabling issues to review."));
        assert_eq!(health(&r1(), &[healthy("a", 1)], (0, 2, 1)).parts[2].score, 0.8);
        assert_eq!(health(&r1(), &[healthy("a", 1)], (usize::MAX, 0, 0)).parts[2].score, 0.);
    }

    /// Servers with two cords on strips with too few outlets: it used to say 95.
    #[test]
    fn gear_without_power_never_makes_a_good_rack() {
        let sources = |a| vec![strip("pa", PowerFeed::A, a, 42), strip("pb", PowerFeed::B, 8, 42)];
        let with = |a, count: i32| {
            let gear = (1..=count).map(|u| healthy(&format!("s{u:02}"), u));
            health(&r1(), &[sources(a), gear.collect()].concat(), (0, 0, 0))
        };
        assert_eq!(with(8, 8).score, Some(100));
        let short = with(8, 10);
        assert_eq!(short.biggest_risk(), "2 devices have no power now.");
        // It comes before links that are only not written down.
        let gear: Vec<Device> = (1..=10).map(|u| healthy(&format!("s{u:02}"), u)).collect();
        let bare = health(&r1(), &[sources(8), gear].concat(), (90, 90, 0));
        assert_eq!(bare.biggest_risk(), "2 devices have no power now.");
        assert_eq!((short.score, short.band()), (Some(67), Some(Band::Fair)));
        let more: Vec<u8> = (8..14).map(|n| with(8, n).score.unwrap()).collect();
        assert!(more.windows(2).all(|w| w[1] <= w[0]), "{more:?}");
    }

    /// A rack that has lost its last strip said 94, and 77 with it.
    #[test]
    fn a_rack_without_a_strip_has_no_score_and_says_so() {
        let h = bare(&r1(), &[healthy("a", 1)], (0, 0, 0));
        assert_eq!((h.score, h.band(), h.biggest_risk()), (None, None, NOT_WEIGHED));
        assert_eq!(h.parts.iter().map(|p| p.part).collect::<Vec<_>>(), [Part::Capacity, Part::Cabling]);
        // Nothing in it has a cord, so there is nothing to weigh.
        assert_eq!(bare(&r1(), &[racked("p", PatchPanel, 1, 1)], (0, 0, 0)).score, Some(100));
    }

    /// All on one feed was 67 with none, four and seven of eight dark.
    #[test]
    fn each_device_with_power_again_is_seen_in_the_score() {
        let with = |outlets| {
            let gear = (1..=8).map(|u| Device { power_feed: None, ..healthy(&format!("s{u}"), u) });
            let gear: Vec<Device> = gear.chain([strip("pa", PowerFeed::A, outlets, 42)]).collect();
            health(&r1(), &gear, (0, 0, 0)).score.unwrap()
        };
        let all: Vec<u8> = (0..=8).map(with).collect();
        assert!(all.windows(2).all(|w| w[0] < w[1]), "{all:?}");
        assert_eq!((all[0], all[8]), (33, 67));
    }

    /// Strips, cords and outlets go one at a time until there is none, and the score never rises.
    /// Read the other way, it never falls when they come back.
    #[test]
    fn a_rack_that_loses_something_never_scores_better() {
        use nexmap_model::{DevicePart, Id, Interface, PartKind, PortRef, RackCable};

        use crate::{Focus, analysis::analyse, power::keep_feeds};

        let mut dice = Dice(11);
        let (mut steps, mut fell, mut ended) = (0, 0, 0);
        for case in 0..600 {
            let mut doc = document([r1()], [], []);
            // One strip in two racks of three says what it holds. Where two on one feed do, a cord
            // that goes over to the other one is a relief, and rightly so. So it is where a transfer
            // switch puts more on a strip than that can hold, and loses some of it.
            let rated = dice.below(3) > 0;
            // Enough outlets for all, where cords are pulled: see below.
            let short = dice.one_in(2);
            for (i, feed) in [PowerFeed::A, PowerFeed::B, PowerFeed::A].into_iter().enumerate() {
                if i < 2 || !rated && dice.one_in(2) {
                    let outlets = if short { 1 + dice.below(8) } else { 24 };
                    let amps = rated.then(|| 2. + dice.below(20) as f64);
                    let volts = amps.map(|_| 100.);
                    let bay = Some([Bay::Right, Bay::Left, Bay::Right][i].clone());
                    let strip = strip(&format!("p{i}"), feed, outlets, 42);
                    doc.devices.insert(Device { bay, rated_amps: amps, rated_volts: volts, ..strip });
                }
            }
            if !rated && dice.one_in(2) {
                let count = if short { 1 + dice.below(8) } else { 24 };
                let outlets = (0..count).map(|i| Interface::new(format!("C13-{i}")));
                let look = Some("transfer".into());
                let ats = Device { look, interfaces: outlets.collect(), ..racked("ats", Ups, 40, 1) };
                doc.devices.insert(Device { power_feed: Some(PowerFeed::Both), ..ats });
            }
            for u in 1..=2 + dice.below(8) as i32 {
                let feed =
                    [PowerFeed::A, PowerFeed::B, PowerFeed::Both, PowerFeed::Both][dice.below(4)].clone();
                let watts = Some(50. * (1 + dice.below(8)) as f64);
                let cords = if feed == PowerFeed::Both { 2 } else { 1 };
                let mut unit = Device { power_feed: Some(feed), watts, ..healthy(&format!("s{u}"), u) };
                for n in 0..cords {
                    let id: Id = format!("s{u}-{n}").as_str().into();
                    unit.parts.push(DevicePart { id: id.clone(), ..DevicePart::new(PartKind::Supply) });
                    let kind = Some("C14 inlet".into());
                    unit.interfaces.push(Interface {
                        id: id.clone(),
                        part_id: Some(id),
                        kind,
                        ..port("PSU")
                    });
                }
                doc.devices.insert(unit);
            }
            // Some cords are drawn, and not always where they are meant to go.
            let mut free: Vec<PortRef> = doc
                .devices
                .iter()
                .filter(|d| d.device_type == Ups)
                .flat_map(|d| d.interfaces.iter().map(|p| at(d.id.as_str(), p.id.as_str())))
                .collect();
            let inlets: Vec<PortRef> = doc
                .devices
                .iter()
                .filter(|d| d.device_type != Ups)
                .flat_map(|d| d.interfaces.iter().map(|p| at(d.id.as_str(), p.id.as_str())))
                .collect();
            for inlet in inlets {
                if dice.one_in(2) && !free.is_empty() {
                    let outlet = free.swap_remove(dice.below(free.len()));
                    doc.rack_cables
                        .insert(RackCable { length_ft: Some(3.), ..RackCable::new(outlet, inlet, "#000") });
                }
            }
            let judge = |doc: &Document| analyse(doc, Focus::default()).racks[0].health.clone();
            let mut was = judge(&doc);
            loop {
                let before = doc.clone();
                let strips: Vec<Id> =
                    doc.devices.iter().filter(|d| d.device_type == Ups).map(|d| d.id.clone()).collect();
                if strips.is_empty() {
                    ended += 1;
                    break;
                }
                let strip = strips[dice.below(strips.len())].clone();
                let what = match dice.below(8) {
                    0 => {
                        doc.remove_devices(&[strip.clone()].into());
                        format!("strip {strip}")
                    }
                    // Where outlets are short, the one that comes free may go to gear that was dark.
                    1..=3 if !short => {
                        let count = doc.rack_cables.len();
                        let Some(id) = doc.rack_cables.ids().nth(dice.below(count)).cloned() else {
                            continue;
                        };
                        doc.rack_cables.remove(id.as_str());
                        format!("cord {id}")
                    }
                    _ => {
                        let mut gone = None;
                        doc.devices.update(strip.as_str(), |d| gone = d.interfaces.pop());
                        let Some(gone) = gone else { continue };
                        let end = at(strip.as_str(), gone.id.as_str());
                        doc.rack_cables.retain(|c| c.a_end != end && c.b_end != end);
                        format!("outlet of {strip}")
                    }
                };
                keep_feeds(&before, &mut doc);
                let now = judge(&doc);
                steps += 1;
                // Like gear, a transfer switch asks for outlets. Without one that finds none, no less is on.
                if what == "strip ats" && now.score > was.score {
                    let leads = crate::power::leads(&before);
                    let gear: Vec<&Device> = before.devices.iter().collect();
                    let power = RackPower::with_leads(before.racks.iter().next().unwrap(), &gear, &leads);
                    assert_ne!(power.inputs[&strip].1, [true; 2], "{case}: {was:?} {now:?}");
                    was = now;
                    continue;
                }
                fell += usize::from(now.score < was.score);
                assert!(now.score <= was.score, "{case} {what}: {was:?} {now:?}");
                was = now;
            }
        }
        assert!(steps > 5000 && fell > 1500 && ended == 600, "{steps} {fell} {ended}");
    }

    /// The score is of the gear. A switch that trips takes gear with it, and one that nothing is in
    /// does no good, so neither ever makes a rack better.
    #[test]
    fn a_transfer_switch_that_trips_or_is_empty_never_scores_better() {
        use nexmap_model::{DevicePart, Id, Interface, PartKind, RackCable};

        use crate::{Focus, analysis::analyse};

        let judge = |doc: &Document| {
            let report = &analyse(doc, Focus::default()).racks[0];
            (report.health.clone(), report.power.clone())
        };
        let mut dice = Dice(5);
        let with_supplies = |mut device: Device, count: usize| {
            for n in 0..count {
                let id: Id = format!("{}-{n}", device.id).as_str().into();
                device.parts.push(DevicePart { id: id.clone(), ..DevicePart::new(PartKind::Supply) });
                let kind = Some("C14 inlet".into());
                device.interfaces.push(Interface { id: id.clone(), part_id: Some(id), kind, ..port("PSU") });
            }
            device
        };
        let (mut trips, mut fell, mut empty) = (0, 0, 0);
        for case in 0..4000 {
            let mut doc = document([r1()], [], []);
            for (i, feed) in [PowerFeed::A, PowerFeed::B].into_iter().enumerate() {
                if !dice.one_in(4) {
                    let bay = Some([Bay::Right, Bay::Left][i].clone());
                    let (rated_amps, rated_volts) = (dice.one_in(3).then_some(8.), Some(100.));
                    let strip = strip(&format!("p{i}"), feed, 1 + dice.below(12), 42);
                    doc.devices.insert(Device { bay, rated_amps, rated_volts, ..strip });
                }
            }
            for u in 1..=1 + dice.below(8) as i32 {
                let feed = [PowerFeed::A, PowerFeed::B, PowerFeed::Both][dice.below(3)].clone();
                let watts = Some(100. * dice.below(6) as f64);
                let unit = Device { power_feed: Some(feed), watts, ..healthy(&format!("s{u}"), u) };
                doc.devices.insert(with_supplies(unit, dice.below(3)));
            }
            let without = doc.clone();
            let look = Some("transfer".into());
            let interfaces = (0..1 + dice.below(8)).map(|i| Interface::new(format!("C13-{i}"))).collect();
            let feed = [PowerFeed::A, PowerFeed::B, PowerFeed::Both][dice.below(3)].clone();
            let ats = Device {
                look,
                interfaces,
                power_feed: Some(feed),
                rated_volts: Some(100.),
                ..healthy("ats", 40)
            };
            let ats = Device { device_type: Ups, rated_amps: Some(1000.), watts: None, ..ats };
            doc.devices.insert(with_supplies(ats, dice.below(3)));
            // Some cords are drawn, and not always where they are meant to go.
            let ports = |outlets: bool| -> Vec<_> {
                let of = |d: &Device| d.device_type == Ups;
                let all = doc.devices.iter().flat_map(|d| d.interfaces.iter().map(move |p| (d, p)));
                all.filter(|(d, p)| if outlets { of(d) && p.part_id.is_none() } else { p.part_id.is_some() })
                    .map(|(d, p)| at(d.id.as_str(), p.id.as_str()))
                    .collect()
            };
            let (mut free, inlets) = (ports(true), ports(false));
            for inlet in inlets {
                if dice.one_in(3) && !free.is_empty() {
                    let outlet = free.swap_remove(dice.below(free.len()));
                    if outlet.device_id != inlet.device_id {
                        doc.rack_cables.insert(RackCable {
                            length_ft: Some(3.),
                            ..RackCable::new(outlet, inlet, "#000")
                        });
                    }
                }
            }

            let (holds, power) = judge(&doc);
            doc.devices.update("ats", |d| d.rated_amps = Some(3.));
            let (tight, power_tight) = judge(&doc);
            if power_tight.strips_and_switches().any(|s| s.strip.as_str() == "ats" && s.load.gives_out()) {
                trips += 1;
                fell += usize::from(tight.score < holds.score);
                assert!(tight.score <= holds.score, "{case}: {holds:?} {tight:?}");
            }
            if power.cords.iter().all(|c| c.plug.as_ref().is_none_or(|p| p.strip.as_str() != "ats")) {
                empty += 1;
                let mut without = without;
                for cable in doc.rack_cables.iter() {
                    if cable.a_end.device_id.as_str() != "ats" && cable.b_end.device_id.as_str() != "ats" {
                        without.rack_cables.insert(cable.clone());
                    }
                }
                let (was, _) = judge(&without);
                assert!(holds.score <= was.score, "{case}: {was:?} {holds:?}");
            }
        }
        assert!(trips > 500 && fell > 200 && empty > 500, "{trips} {fell} {empty}");
    }

    #[test]
    fn links_without_a_cable_lower_the_cabling() {
        let score = |findings, links, uncabled| {
            cabling(Cables { findings, cables: 0, unmeasured: 0, links, uncabled })
        };
        assert_eq!(score(0, 5, 5), (0., "5 links on this rack have no cabling.".into()));
        assert_eq!(score(0, 4, 1), (0.75, "1 link on this rack has no cabling.".into()));
        assert_eq!(
            score(1, 4, 2),
            (0.25, "1 cabling issue to review, and 2 links on this rack have no cabling.".into())
        );
        assert_eq!(score(0, 5, 0), (1., "Cabling is clean.".into()));
    }

    #[test]
    fn two_supplies_on_one_feed_are_a_risk_though_nobody_said_what_they_draw() {
        let supply = |id: &str| nexmap_model::DevicePart {
            id: id.into(),
            feed: Some(PowerFeed::A),
            ..nexmap_model::DevicePart::new(nexmap_model::PartKind::Supply)
        };
        let server = Device { parts: vec![supply("1"), supply("2")], watts: None, ..healthy("a", 1) };
        let h = health(&r1(), &[server], (0, 0, 0));
        assert_eq!(h.biggest_risk(), "1 device on one power feed.");
    }

    #[test]
    fn gear_that_says_nothing_about_its_power_is_on_one_feed_and_no_good_sign() {
        let drawn: Vec<Device> = (1..=5).map(|u| racked(&format!("d{u}"), Switch, u, 1)).collect();
        let h = health(&r1(), &drawn, (0, 0, 0));
        assert_eq!((h.score, h.biggest_risk()), (Some(77), "5 devices on one power feed."));
        // A panel has no cord, so there is nothing to lose.
        assert_eq!(health(&r1(), &[racked("p", PatchPanel, 1, 1)], (0, 0, 0)).score, Some(100));
    }

    #[test]
    fn a_small_fault_among_many_devices_is_not_rounded_away() {
        let mut gear: Vec<Device> = (1..=400).map(|u| healthy(&format!("d{u}"), u)).collect();
        gear.push(Device { power_feed: None, watts: None, ..healthy("one", 401) });
        let h = health(&rack("r1", 2000), &gear, (0, 0, 0));
        assert_eq!((h.score, h.parts[1].percent()), (Some(99), 99));
        assert_eq!(h.biggest_risk(), "1 device on one power feed.");
    }

    #[test]
    fn a_score_says_what_it_does_not_know() {
        let sources = [strip("pa", PowerFeed::A, 2, 42), strip("pb", PowerFeed::B, 2, 42)];
        let with = |gear: Device| [sources.to_vec(), vec![gear]].concat();
        let h = health(&r1(), &with(healthy("s", 5)), (0, 0, 0));
        assert_eq!((h.score, h.biggest_risk()), (Some(100), "No risks found. Not everything is known."));
        let words = "2 power strips have no rating, so nobody can say whether they hold the load.";
        assert_eq!(h.unsure.as_deref(), Some(words));
        let rated = |d: Device| Device { rated_amps: Some(16.), rated_volts: Some(230.), ..d };
        let mut gear: Vec<Device> = sources.into_iter().map(rated).collect();
        gear.push(healthy("s", 5));
        assert_eq!(health(&r1(), &gear, (0, 0, 0)).unsure, None);
        let battery = Device { rated_watts: Some(900.), ..racked("u", Ups, 1, 2) };
        let mut backed = [&[battery], gear.as_slice()].concat();
        let words = "1 UPS unit does not say which feed is on it, so nothing counts as being there.";
        assert_eq!(health(&r1(), &backed, (0, 0, 0)).unsure.as_deref(), Some(words));
        backed[0].power_feed = Some(PowerFeed::A);
        assert_eq!(health(&r1(), &backed, (0, 0, 0)).unsure, None);
        gear[2].watts = None;
        let words = "1 device does not say what it draws, so the load is higher than it seems.";
        assert_eq!(health(&r1(), &gear, (0, 0, 0)).unsure.as_deref(), Some(words));
        assert_eq!(health(&r1(), &[racked("p", PatchPanel, 1, 1)], (0, 0, 0)).unsure, None);
    }
}
