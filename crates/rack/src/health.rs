//! One score for a rack, out of 100, and what weighs on it most.

use std::collections::BTreeMap;

use nexmap_model::Device;

use crate::{
    budget::RackBudget,
    gear::{carries_a_feed, is_rack_ups, plural, positive},
    power::{DarkReason, FeedBalance, RackPower, StripLoad, percent},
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

/// What there is to say about the cables of a rack.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cables {
    /// Findings about cabling that touch the rack.
    pub findings: usize,
    pub cables: usize,
    /// Those without a length.
    pub unmeasured: usize,
    /// Links of the diagram to gear in the rack, from gear in this one or another.
    pub links: usize,
    /// Those that no cable carries.
    pub uncabled: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Health {
    /// From 0 to 100.
    pub score: u8,
    pub parts: [PartScore; 3],
    /// Gear without an asset tag or a model. Good to have on paper, and no risk to a rack, so
    /// it takes nothing off the score.
    pub untagged: usize,
    /// What the power of this rack was not weighed against, because nobody has typed it.
    pub unsure: Option<String>,
}

impl Health {
    pub fn band(&self) -> Band {
        Band::of(self.score)
    }

    /// The note of the weakest part.
    pub fn biggest_risk(&self) -> &str {
        if self.score >= 100 {
            return match self.unsure {
                Some(_) => "No risks found. Not everything is known.",
                None => "No risks. This rack is in good shape.",
            };
        }
        self.parts.iter().min_by(|a, b| a.score.total_cmp(&b.score)).map_or("", |p| &p.note)
    }

    pub fn new(gear: &[&Device], budget: &RackBudget, power: &RackPower, cables: Cables) -> Self {
        let part = |part, (score, note): (f64, String)| PartScore { part, score, note };
        let parts = [
            part(Part::Capacity, capacity(budget)),
            part(Part::Redundancy, redundancy(gear, power)),
            part(Part::Cabling, cabling(cables)),
        ];
        let faultless = parts.iter().all(|p| p.score >= 1.);
        let score = if faultless { 1. } else { parts.iter().map(|p| p.score).sum::<f64>() / 3. };
        Self { score: whole(score), parts, untagged: untagged(gear), unsure: unsure(gear, power) }
    }
}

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
        let [a, b] = FeedBalance::of([*device]).normal;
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
    let imbalance = FeedBalance::of(gear.iter().copied()).imbalance();
    let share = |count: usize| count as f64 / power.powered().max(1) as f64;
    // What a strip or a UPS takes with it when it gives out is weighed as that, further down.
    let gives = |reason: &DarkReason| matches!(reason, DarkReason::UpsOverload | DarkReason::StripTrips);
    let given: usize = reasons.iter().filter(|(reason, _)| gives(reason)).map(|(_, count)| count).sum();
    let score = (1. - share(dark - given) * 0.7 - one_sided(gear, power) * 0.3).clamp(0., 1.);
    if let Some(&none) = reasons.get(&DarkReason::Unpowered) {
        let has = if none == 1 { "has" } else { "have" };
        let note = format!("{} {has} no power now.", plural(none, "device"));
        return (score.min(BROKEN * (1. - share(none))), note);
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
                DarkReason::SingleCorded | DarkReason::OneFeed => format!("{who} on one power feed."),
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
    let strips = power.strips.iter().filter(unrated).count();
    let switches = power.switches.iter().map(|s| &s.strip).filter(unrated).count();
    let unsaid = gear.iter().filter(|d| is_rack_ups(d) && !carries_a_feed(d)).count();
    if unsaid > 0 {
        let (does, it) = if unsaid == 1 { ("does", "it") } else { ("do", "them") };
        let who = plural(unsaid, "UPS unit");
        return Some(format!(
            "{who} {does} not say which feed is on {it}, so nothing counts as being there."
        ));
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

fn cabling(of: Cables) -> (f64, String) {
    let Cables { findings, cables, unmeasured, links, uncabled } = of;
    let missing = uncabled as f64 / links.max(1) as f64;
    let without = || {
        format!(
            "{} no cabling",
            if uncabled == 1 { "1 link has".into() } else { format!("{uncabled} links have") }
        )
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
    use nexmap_model::{DeviceType::*, PowerFeed, Rack};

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
    fn health(rack: &Rack, gear: &[Device], (findings, cables, unmeasured): (usize, usize, usize)) -> Health {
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
        assert_eq!((h.score, h.band()), (100, Band::Good));
        assert_eq!(h.biggest_risk(), "No risks. This rack is in good shape.");
        assert_eq!(health(&r1(), &[], (0, 0, 0)).score, 100);
        assert_eq!(
            [95, 80, 79, 50, 49].map(Band::of),
            [Band::Good, Band::Good, Band::Fair, Band::Fair, Band::Poor]
        );
    }

    #[test]
    fn going_over_a_cap_costs_the_whole_of_capacity() {
        let h = health(&Rack { max_watts: Some(100.), ..r1() }, &[healthy("a", 1)], (0, 0, 0));
        assert_eq!((h.parts[0].score, h.score, h.biggest_risk()), (0., 67, "Over the power cap."));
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
        assert_eq!((h.score, h.untagged), (100, 1));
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
        assert_eq!(with(8, 8).score, 100);
        let short = with(8, 10);
        assert_eq!(short.biggest_risk(), "2 devices have no power now.");
        assert_eq!((short.score, short.band()), (75, Band::Fair));
        let more: Vec<u8> = (8..14).map(|n| with(8, n).score).collect();
        assert!(more.windows(2).all(|w| w[1] <= w[0]), "{more:?}");
    }

    /// Whatever is taken away, a rack that loses more has no better score: gear without power, and
    /// what goes dark with either feed.
    #[test]
    fn more_loss_never_scores_better() {
        use std::collections::BTreeSet;

        use nexmap_model::Id;

        use crate::{gear::Feed, power::FeedFailure};
        // [without power now, dark when A fails, dark when B fails]
        let losses = |gear: &[Device]| -> [BTreeSet<Id>; 3] {
            let gear: Vec<&Device> = gear.iter().collect();
            let power = RackPower::new(&r1(), &gear);
            let [a, b] = Feed::BOTH.map(|feed| FeedFailure::new(feed, [&power]).dark);
            let now = a.iter().filter(|(_, why)| **why == DarkReason::Unpowered);
            [now.map(|(id, _)| id.clone()).collect(), a.into_keys().collect(), b.into_keys().collect()]
        };
        let score = |gear: &[Device]| {
            let h = health(&r1(), gear, (0, 0, 0));
            (h.score, h.parts[1].score)
        };
        let mut state = 7_u64;
        let mut below = |n: usize| {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) as usize % n
        };
        let (mut worse, mut darker) = (0, 0);
        for case in 0..4000 {
            let mut gear = Vec::new();
            for (id, feed) in [("pa", PowerFeed::A), ("pb", PowerFeed::B), ("pc", PowerFeed::A)] {
                if below(4) > 0 {
                    let rated = (below(2) == 0).then(|| 2. + below(12) as f64);
                    let strip = strip(id, feed, 1 + below(7), 42);
                    gear.push(Device { rated_amps: rated, rated_volts: rated.map(|_| 100.), ..strip });
                }
            }
            for u in 1..=1 + below(9) as i32 {
                let feed = [PowerFeed::A, PowerFeed::B, PowerFeed::Both, PowerFeed::Both][below(4)].clone();
                let watts = Some(50. * (1 + below(8)) as f64);
                gear.push(Device { power_feed: Some(feed), watts, ..healthy(&format!("s{u}"), u) });
            }
            let mut after = gear.clone();
            let at = below(gear.len());
            let one = &mut after[at];
            if one.power_feed == Some(PowerFeed::Both) {
                one.power_feed = Some([PowerFeed::A, PowerFeed::B][below(2)].clone());
            } else if one.device_type == Ups && (one.interfaces.len() < 2 || below(3) == 0) {
                after.remove(at);
            } else if one.device_type == Ups {
                one.interfaces.pop();
            } else {
                continue;
            }
            let (before, then) = (losses(&gear), losses(&after));
            let (high, low) = (score(&gear), score(&after));
            // Nobody has drawn the power of a rack without a strip, so nothing is known of it.
            let drawn = after.iter().any(|d| d.device_type == Ups);
            if drawn && before[0].len() < then[0].len() {
                darker += 1;
                assert!(low <= high, "{case}: {high:?} {low:?} {before:?} {then:?}");
            }
            if before != then && before.iter().zip(&then).all(|(b, t)| b.is_subset(t)) {
                worse += 1;
                assert!(low <= high, "{case}: {high:?} {low:?} {before:?} {then:?}");
            }
        }
        assert!(worse > 500 && darker > 200, "{worse} {darker}");
    }

    #[test]
    fn links_without_a_cable_lower_the_cabling() {
        let score = |findings, links, uncabled| {
            cabling(Cables { findings, cables: 0, unmeasured: 0, links, uncabled })
        };
        assert_eq!(score(0, 5, 5), (0., "5 links have no cabling.".into()));
        assert_eq!(score(0, 4, 1), (0.75, "1 link has no cabling.".into()));
        assert_eq!(score(1, 4, 2), (0.25, "1 cabling issue to review, and 2 links have no cabling.".into()));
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
        assert_eq!((h.score, h.biggest_risk()), (77, "5 devices on one power feed."));
        // A panel has no cord, so there is nothing to lose.
        assert_eq!(health(&r1(), &[racked("p", PatchPanel, 1, 1)], (0, 0, 0)).score, 100);
    }

    #[test]
    fn a_small_fault_among_many_devices_is_not_rounded_away() {
        let mut gear: Vec<Device> = (1..=400).map(|u| healthy(&format!("d{u}"), u)).collect();
        gear.push(Device { power_feed: None, watts: None, ..healthy("one", 401) });
        let h = health(&rack("r1", 2000), &gear, (0, 0, 0));
        assert_eq!((h.score, h.parts[1].percent()), (99, 99));
        assert_eq!(h.biggest_risk(), "1 device on one power feed.");
    }

    #[test]
    fn a_score_says_what_it_does_not_know() {
        let sources = [strip("pa", PowerFeed::A, 2, 42), strip("pb", PowerFeed::B, 2, 42)];
        let with = |gear: Device| [sources.to_vec(), vec![gear]].concat();
        let h = health(&r1(), &with(healthy("s", 5)), (0, 0, 0));
        assert_eq!((h.score, h.biggest_risk()), (100, "No risks found. Not everything is known."));
        let words = "2 power strips have no rating, so nobody can say whether they hold the load.";
        assert_eq!(h.unsure.as_deref(), Some(words));
        let rated = |d: Device| Device { rated_amps: Some(16.), rated_volts: Some(230.), ..d };
        let mut gear: Vec<Device> = sources.into_iter().map(rated).collect();
        gear.push(healthy("s", 5));
        assert_eq!(health(&r1(), &gear, (0, 0, 0)).unsure, None);
        let battery = Device { rated_watts: Some(900.), ..racked("u", Ups, 1, 2) };
        let mut backed = vec![battery, healthy("s", 5)];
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
