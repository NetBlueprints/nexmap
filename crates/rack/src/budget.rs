//! Space, power, weight and depth used, for a rack and for the whole row.

use nexmap_model::{Device, Id, Rack};

use crate::{
    Fleet,
    gear::{Side, figure, needs_power_cord, positive},
    placement::{Fixing, Slot, height_of},
    power::kilowatts,
};

/// Pairs too deep to share a unit are listed up to this many per rack.
const MAX_PAIRS: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub struct RackBudget {
    pub height: i32,
    /// Units taken on either face. Rail gear takes none.
    pub used: i32,
    /// How many devices are in it.
    pub gear: usize,
    /// What it draws, as far as the gear says so.
    pub watts: f64,
    /// Gear with a cord that does not say what it draws.
    pub silent: usize,
    pub weight_kg: f64,
    pub max_watts: Option<f64>,
    pub max_weight_kg: Option<f64>,
    pub depth_mm: Option<f64>,
    /// Units deeper than the rack.
    pub too_deep: Vec<Id>,
    /// Front and rear units that share a unit but not the rack's depth.
    pub deep_pairs: Vec<(Id, Id)>,
}

impl RackBudget {
    pub fn free(&self) -> i32 {
        (self.height - self.used).max(0)
    }

    /// From 0 to 1.
    pub fn fullness(&self) -> f64 {
        f64::from(self.used) / f64::from(self.height.max(1))
    }

    pub fn over_watts(&self) -> bool {
        self.max_watts.is_some_and(|max| self.watts > max)
    }

    pub fn over_weight(&self) -> bool {
        self.max_weight_kg.is_some_and(|max| self.weight_kg > max)
    }

    /// "1.30 kW of 3.00 kW"
    pub fn power_words(&self) -> String {
        power_words(self.watts, self.gear, self.max_watts)
    }

    /// What the sum of the power leaves out, where there is a sum.
    pub fn power_missing(&self) -> Option<String> {
        match self.silent {
            _ if self.watts <= 0. => None,
            0 => None,
            1 => Some("1 device does not say what it draws and is not in the power.".into()),
            n => Some(format!("{n} devices do not say what they draw and are not in the power.")),
        }
    }

    /// "55 kg of 400 kg"
    pub fn weight_words(&self) -> String {
        weight_words(self.weight_kg, self.gear, self.max_weight_kg)
    }

    pub fn over_depth(&self) -> bool {
        !self.too_deep.is_empty() || !self.deep_pairs.is_empty()
    }
}

/// What some gear draws together, against the most it may. When none of it says, the sum is
/// not nothing: it is not known.
pub fn power_words(watts: f64, gear: usize, most: Option<f64>) -> String {
    against(watts, gear, most, kilowatts)
}

/// The same for what it weighs.
pub fn weight_words(kg: f64, gear: usize, most: Option<f64>) -> String {
    against(kg, gear, most, |kg| format!("{kg:.0} kg"))
}

fn against(sum: f64, gear: usize, most: Option<f64>, say: fn(f64) -> String) -> String {
    match (sum > 0. || gear == 0, most) {
        (true, Some(most)) => format!("{} of {}", say(sum), say(most)),
        (true, None) => say(sum),
        (false, Some(most)) => format!("not known, at most {}", say(most)),
        (false, None) => "not known".into(),
    }
}

/// Which units are taken, U1 first, on one face or on either.
pub fn occupied(rack: &Rack, gear: &[&Device], side: Option<Side>) -> Vec<bool> {
    let height = height_of(rack);
    let mut taken = vec![false; height as usize];
    for slot in gear.iter().map(|d| Slot::of(d)) {
        if slot.fixing == Fixing::Rail || side.is_some_and(|s| s != slot.side) {
            continue;
        }
        let top = slot.top().min(i64::from(height));
        for unit in i64::from(slot.ru).max(1)..=top {
            taken[unit as usize - 1] = true;
        }
    }
    taken
}

/// `gear` is what is mounted in `rack`, as [`Fleet::gear_in`] gives it.
pub fn rack_budget(rack: &Rack, gear: &[&Device]) -> RackBudget {
    let depth_mm = positive(rack.depth_mm);
    let (too_deep, deep_pairs) = depth_mm.map(|limit| depth_problems(gear, limit)).unwrap_or_default();
    RackBudget {
        height: height_of(rack),
        used: occupied(rack, gear, None).into_iter().filter(|t| *t).count() as i32,
        gear: gear.len(),
        // Nothing adds up to minus zero, and would be written so.
        watts: gear.iter().map(|d| figure(d.watts)).sum::<f64>() + 0.,
        silent: gear.iter().filter(|d| needs_power_cord(d) && positive(d.watts).is_none()).count(),
        weight_kg: gear.iter().map(|d| figure(d.weight_kg)).sum::<f64>() + 0.,
        max_watts: rack.max_watts.filter(|w| w.is_finite()),
        max_weight_kg: rack.max_weight_kg.filter(|w| w.is_finite()),
        depth_mm,
        too_deep,
        deep_pairs,
    }
}

/// Only judges gear that records a depth, and leaves out pairs that already
/// count as a collision.
fn depth_problems(gear: &[&Device], limit: f64) -> (Vec<Id>, Vec<(Id, Id)>) {
    let measured: Vec<(Slot, f64, &Device)> = gear
        .iter()
        .map(|d| (Slot::of(d), *d))
        .filter(|(s, _)| s.fixing == Fixing::Rack)
        .filter_map(|(s, d)| Some((s, s.depth_mm?, d)))
        .collect();
    let too_deep = measured.iter().filter(|(_, mm, _)| *mm > limit).map(|(.., d)| d.id.clone()).collect();

    let mut rears: Vec<_> = measured.iter().filter(|(s, ..)| s.side == Side::Rear).collect();
    rears.sort_by_key(|(s, ..)| s.ru);
    let mut pairs = Vec::new();
    for (front, front_mm, a) in measured.iter().filter(|(s, ..)| s.side == Side::Front) {
        for (rear, rear_mm, b) in rears.iter().take_while(|(s, ..)| i64::from(s.ru) <= front.top()) {
            let clash =
                front.shares_units(rear) && front_mm + rear_mm > limit && !front.collides(rear, Some(limit));
            if clash && pairs.len() < MAX_PAIRS {
                pairs.push((a.id.clone(), b.id.clone()));
            }
        }
    }
    (too_deep, pairs)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FleetBudget {
    pub racks: usize,
    pub height: i32,
    pub used: i32,
    pub gear: usize,
    pub watts: f64,
    /// The power caps that are set, added up. 0 when none is.
    pub max_watts: f64,
    pub weight_kg: f64,
    /// A rack is over its power or weight cap.
    pub any_over: bool,
}

impl FleetBudget {
    pub fn total<'b>(budgets: impl IntoIterator<Item = &'b RackBudget>) -> Self {
        budgets.into_iter().fold(Self::default(), |sum, b| Self {
            racks: sum.racks + 1,
            height: sum.height.saturating_add(b.height),
            used: sum.used.saturating_add(b.used),
            gear: sum.gear + b.gear,
            watts: sum.watts + b.watts,
            max_watts: sum.max_watts + figure(b.max_watts),
            weight_kg: sum.weight_kg + b.weight_kg,
            any_over: sum.any_over || b.over_watts() || b.over_weight(),
        })
    }

    pub fn free(&self) -> i32 {
        (self.height - self.used).max(0)
    }

    pub fn of(fleet: &Fleet) -> Self {
        let budgets: Vec<_> =
            fleet.racks().iter().map(|r| rack_budget(r, fleet.gear_in(r.id.as_str()))).collect();
        Self::total(&budgets)
    }
}

#[cfg(test)]
mod tests {
    use nexmap_model::{DeviceType::*, Face, Mount, Rack};

    use super::*;
    use crate::testing::*;

    fn budget(rack: &Rack, gear: &[Device]) -> RackBudget {
        rack_budget(rack, &gear.iter().collect::<Vec<_>>())
    }

    #[test]
    fn a_unit_used_front_and_rear_counts_once_and_rail_gear_not_at_all() {
        let rear = Device { side: Some(Face::Rear), ..racked("b", PatchPanel, 4, 1) };
        let rail = Device { mount: Some(Mount::Rail), weight_kg: Some(5.), ..racked("p", Ups, 1, 6) };
        let b = budget(&rack("r1", 10), &[racked("a", PatchPanel, 4, 2), rear.clone(), rail.clone()]);
        assert_eq!((b.used, b.free(), b.weight_kg), (2, 8, 5.));
        let gear = [&racked("a", PatchPanel, 4, 2), &rear, &rail];
        let units = |side| occupied(&rack("r1", 10), &gear, side).iter().filter(|t| **t).count();
        assert_eq!((units(Some(Side::Front)), units(Some(Side::Rear)), units(None)), (2, 1, 2));
    }

    #[test]
    fn an_empty_rack_does_not_use_minus_zero() {
        let b = budget(&rack("r1", 42), &[]);
        assert_eq!((format!("{:.2}", b.watts), format!("{:.0}", b.weight_kg)), ("0.00".into(), "0".into()));
    }

    #[test]
    fn what_the_power_leaves_out_is_said() {
        let known = Device { watts: Some(700.), ..racked("a", Server, 1, 1) };
        // A patch panel draws nothing, and needs no word about it.
        let gear = [known.clone(), racked("b", Server, 2, 1), racked("p", PatchPanel, 3, 1)];
        let words = budget(&rack("r1", 42), &gear).power_missing();
        assert_eq!(words.as_deref(), Some("1 device does not say what it draws and is not in the power."));
        assert_eq!(budget(&rack("r1", 42), &[known]).power_missing(), None);
        assert_eq!(budget(&rack("r1", 42), &gear[1..]).power_missing(), None, "not known at all");
    }

    #[test]
    fn caps_are_only_checked_when_they_are_set() {
        let gear = [
            Device { watts: Some(700.), weight_kg: Some(30.), ..racked("a", Server, 1, 1) },
            Device { watts: Some(400.), weight_kg: Some(25.), ..racked("b", Server, 2, 1) },
        ];
        let b = budget(&rack("r1", 42), &gear);
        assert_eq!((b.watts, b.weight_kg, b.over_watts(), b.over_weight()), (1100., 55., false, false));
        assert_eq!((b.power_words(), b.weight_words()), ("1.10 kW".into(), "55 kg".into()));
        let capped = Rack { max_watts: Some(1000.), max_weight_kg: Some(50.), ..rack("r1", 42) };
        let b = budget(&capped, &gear);
        assert_eq!(
            (b.power_words(), b.weight_words()),
            ("1.10 kW of 1.00 kW".into(), "55 kg of 50 kg".into())
        );
        // Gear that says nothing does not weigh nothing. An empty rack does.
        let b = budget(&capped, &[racked("a", Server, 1, 1)]);
        let words = ("not known, at most 1.00 kW".into(), "not known, at most 50 kg".into());
        assert_eq!((b.power_words(), b.weight_words()), words);
        assert_eq!(budget(&rack("r1", 42), &[racked("a", Server, 1, 1)]).power_words(), "not known");
        assert_eq!(budget(&rack("r1", 42), &[]).power_words(), "0.00 kW");
        let b = budget(&capped, &gear);
        assert!(b.over_watts() && b.over_weight() && FleetBudget::total([&b]).any_over);
    }

    #[test]
    fn depth_is_judged_only_where_it_is_recorded() {
        let deep = |device: Device, mm, side| Device { depth_mm: Some(mm), side: Some(side), ..device };
        let gear = [
            deep(racked("srv", Server, 10, 1), 750., Face::Front),
            deep(racked("pp1", PatchPanel, 20, 1), 350., Face::Front),
            deep(racked("pp2", PatchPanel, 20, 1), 300., Face::Rear),
            deep(racked("sw", Switch, 30, 1), 400., Face::Front),
            racked("unknown", Switch, 31, 1),
        ];
        let b = budget(&Rack { depth_mm: Some(600.), ..rack("r1", 42) }, &gear);
        assert_eq!(b.too_deep, ["srv".into()]);
        assert_eq!(b.deep_pairs, [("pp1".into(), "pp2".into())]);
        assert!(!budget(&rack("r1", 42), &gear).over_depth());
    }

    #[test]
    fn gear_outside_its_rack_does_not_count_as_space_used() {
        let gear = [
            racked("a", Server, i32::MIN, i32::MAX),
            racked("b", Server, i32::MAX, i32::MAX),
            racked("c", Server, 9, 5),
        ];
        assert_eq!(budget(&rack("r1", 10), &gear).used, 2);
    }
}
