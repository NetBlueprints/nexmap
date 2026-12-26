//! One score for a rack, out of 100, and what weighs on it most.

use nexmap_model::Device;

use crate::{
    budget::RackBudget,
    gear::plural,
    power::{FeedBalance, RackPower, percent},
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

#[derive(Clone, Debug, PartialEq)]
pub struct Health {
    /// From 0 to 100.
    pub score: u8,
    pub parts: [PartScore; 3],
    /// Gear without an asset tag or a model. Good to have on paper, and no risk to a rack, so
    /// it takes nothing off the score.
    pub untagged: usize,
}

impl Health {
    pub fn band(&self) -> Band {
        Band::of(self.score)
    }

    /// The note of the weakest part.
    pub fn biggest_risk(&self) -> &str {
        if self.score >= 100 {
            return "No risks. This rack is in good shape.";
        }
        self.parts.iter().min_by(|a, b| a.score.total_cmp(&b.score)).map_or("", |p| &p.note)
    }

    /// `findings` is how many cabling findings touch the rack. `cables` and
    /// `unmeasured` count its cables, and those without a length.
    pub fn new(
        gear: &[&Device],
        budget: &RackBudget,
        power: &RackPower,
        findings: usize,
        cables: usize,
        unmeasured: usize,
    ) -> Self {
        let part = |part, (score, note): (f64, String)| PartScore { part, score, note };
        let parts = [
            part(Part::Capacity, capacity(budget)),
            part(Part::Redundancy, redundancy(gear, power)),
            part(Part::Cabling, cabling(findings, cables, unmeasured)),
        ];
        let score = (parts.iter().map(|p| p.score).sum::<f64>() / 3. * 100.).round() as u8;
        Self { score, parts, untagged: untagged(gear) }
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

fn redundancy(gear: &[&Device], power: &RackPower) -> (f64, String) {
    let balance = FeedBalance::of(gear.iter().copied());
    let powered = balance.dual_corded + balance.single_corded;
    let mut score = 1.;
    let mut note = "Power redundancy looks good.".to_owned();
    if powered > 0 {
        let dual = balance.dual_corded as f64 / powered as f64;
        let imbalance = balance.imbalance();
        score = (dual * 0.7 + (1. - imbalance) * 0.3).clamp(0., 1.);
        if balance.single_corded > 0 && dual < 0.5 {
            note = format!("{} on one power feed.", plural(balance.single_corded, "device"));
        } else if imbalance >= 0.25 {
            note = format!("Feeds A and B are {} out of balance.", percent(imbalance, 1.));
        } else if balance.single_corded > 0 {
            note = format!("{} on one power feed.", plural(balance.single_corded, "device"));
        }
    }
    // Two cords are no help if what is left cannot carry the load.
    let ups = power.ups.iter().find(|u| u.load.gives_out());
    let strip = power.strips.iter().find(|s| s.load.gives_out());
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
    match gives_out {
        Some(note) => (f64::min(score, 0.3), note),
        None => (score, note),
    }
}

fn cabling(findings: usize, cables: usize, unmeasured: usize) -> (f64, String) {
    if findings > 0 {
        ((1. - findings as f64 * 0.25).max(0.), format!("{} to review.", plural(findings, "cabling issue")))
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
    fn health(rack: &Rack, gear: &[Device], cabling: (usize, usize, usize)) -> Health {
        let gear: Vec<&Device> = gear.iter().collect();
        let (budget, power) = (rack_budget(rack, &gear), RackPower::new(rack, &gear));
        Health::new(&gear, &budget, &power, cabling.0, cabling.1, cabling.2)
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
}
