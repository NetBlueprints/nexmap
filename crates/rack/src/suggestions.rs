//! What to do next with the racks, and fixes for what can be fixed at a press.

use std::collections::BTreeSet;

use nexmap_engine::{LengthUnit, fit::Case};
use nexmap_model::{Airflow, Device, Document, Id, PowerFeed, Rack};

use crate::{
    Fleet,
    analysis::RackReport,
    areas::is_between,
    cabling::{Lanes, MANAGER_REACH, fill_lengths},
    catalogue::gear,
    checks::{self, AS_IS, BETWEEN, CAUTION, Finding, MISFIT, NOTES, TOO_LONG, against_the_airflow},
    gear::{Feed, Side, carries_a_feed, is_full_depth, is_rack_ups, plural, positive},
    joining::unsettled,
    layout::bracket_length,
    models::{fill_depths, known_depth},
    mounting::{Facing, bracket, is_shut_behind, lift, millimetres, on_wall},
    moves,
    placement::{Fixing, Slot, Space, mount_new, place},
    power::{DarkReason, Load, LoadState, balance_feeds, kilos, kilowatts, percent, plan_balance},
    trace::Comparison,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    Error,
    Warn,
    Info,
    /// Nothing wrong: something worth knowing.
    Good,
}

/// The suggestion about links of the diagram that no cable follows.
pub const UNCABLED: &str = "links-not-cabled";
/// The one about links that name other ports than the ones their cable is in.
pub const OTHER_PORTS: &str = "links-on-other-ports";
/// The one about links whose cable goes to another device, or that are a second one for a cable.
pub const OTHER_DEVICES: &str = "links-to-other-devices";
/// The one about cables that reach no device at one of their ends.
pub const LOOSE: &str = "loose-cables";

/// The one about cables that go to another VLAN than the one that is needed there.
pub const OTHER_VLAN: &str = "other-vlan";
/// The one about cables in ports that name no VLAN, for what needs one.
pub const NO_VLAN: &str = "no-vlan";

/// The heading a suggestion goes under.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Topic {
    Capacity,
    Power,
    Cabling,
    Inventory,
}

/// A change that settles a suggestion.
#[derive(Clone, Debug, PartialEq)]
pub enum Fix {
    /// Estimate every missing cable length.
    FillLengths,
    /// Fill in the depth of known models.
    FillDepths,
    /// Move units with one cord between feeds.
    BalanceFeeds,
    AddStrip {
        rack: Id,
        feed: Feed,
    },
    /// Move a unit to a free place in its own rack.
    Move {
        device: Id,
        ru: i32,
    },
    /// Take out cables between ports that no cable joins.
    RemoveCables(Vec<Id>),
    /// Set the switch ports of these cables to the VLANs that are needed at their other end.
    TakeAlong(Vec<Id>),
    /// Put what is usual between the ports of cables that need it.
    PutBetween {
        case: Case,
        cables: Vec<Id>,
    },
    /// Say that this switch gives power on its ports.
    GivesPower(Id),
    /// Say that these have a power supply of their own.
    OwnSupply(Vec<Id>),
}

impl Fix {
    pub fn label(&self) -> String {
        match self {
            Self::FillLengths => "Estimate lengths".into(),
            Self::FillDepths => "Fill in depths".into(),
            Self::BalanceFeeds => "Balance feeds".into(),
            Self::AddStrip { feed, .. } => format!("Add PDU on feed {feed}"),
            Self::Move { ru, .. } => format!("Move to U{ru}"),
            Self::RemoveCables(cables) if cables.len() == 1 => "Remove the cable".into(),
            Self::RemoveCables(cables) => format!("Remove {} cables", cables.len()),
            Self::TakeAlong(cables) if cables.len() == 1 => "Take the VLAN along".into(),
            Self::TakeAlong(cables) => format!("Take all {} along", cables.len()),
            Self::GivesPower(_) => "This switch gives PoE".into(),
            Self::OwnSupply(all) if all.len() == 1 => "It has its own power supply".into(),
            Self::OwnSupply(_) => "They have their own power supply".into(),
            Self::PutBetween { case, cables } => {
                let (one, many) = match case {
                    Case::CageJack => ("Add the module", "modules"),
                    Case::JackFibre | Case::FibreModes => ("Add the converter", "converters"),
                    Case::WideCage => ("Make it a breakout cable", "breakout cables"),
                    _ => ("Use the right cable", "right cables"),
                };
                match (cables.len(), case) {
                    (1, _) => one.into(),
                    (n, Case::CageJack | Case::JackFibre | Case::FibreModes) => format!("Add {n} {many}"),
                    (n, _) => format!("Use {n} {many}"),
                }
            }
        }
    }

    /// Whether it only fills in blanks. The others say something new about the
    /// real rack, so they wait for a person to choose them.
    pub fn is_safe(&self) -> bool {
        matches!(self, Self::FillLengths | Self::FillDepths)
    }

    /// Makes the change. Returns how many objects it changed or added.
    pub fn apply(&self, document: &mut Document, unit: LengthUnit) -> usize {
        match self {
            Self::FillLengths => fill_lengths(document, unit),
            Self::FillDepths => fill_depths(document),
            Self::BalanceFeeds => balance_feeds(document),
            Self::AddStrip { rack, feed } => usize::from(add_strip(document, rack, *feed).is_some()),
            Self::PutBetween { cables, .. } => {
                let mut next = document.clone();
                let done = crate::joining::settle_all(&mut next, cables, "", unit).unwrap_or(0);
                if done > 0 {
                    *document = next;
                }
                done
            }
            Self::RemoveCables(cables) => {
                cables.iter().filter(|id| document.rack_cables.remove(id.as_str()).is_some()).count()
            }
            Self::GivesPower(switch) => crate::poe::say_it_gives(document, switch),
            Self::OwnSupply(devices) => crate::poe::say_own_supply(document, devices),
            Self::TakeAlong(cables) => {
                let odd = moves::open(document).into_iter().filter(|odd| cables.contains(&odd.cable));
                let ends: Vec<_> = odd.filter_map(|odd| Some((odd.cable, odd.plug?))).collect();
                ends.iter().filter(|(cable, plug)| moves::take_along(document, cable, *plug)).count()
            }
            Self::Move { device, ru } => {
                let Some(d) = document.devices.get(device.as_str()) else { return 0 };
                let (Some(rack), slot) = (d.rack_id.clone(), Slot { ru: *ru, ..Slot::of(d) }) else {
                    return 0;
                };
                usize::from(place(document, device.as_str(), rack.as_str(), &slot).is_ok())
            }
        }
    }
}

/// Adds a strip on `feed` in the first rail with room, the rear before the
/// front. `None` when every rail is full.
pub fn add_strip(document: &mut Document, rack: &Id, feed: Feed) -> Option<Id> {
    let strip = gear("pdu")?;
    let space = Space::in_document(document, rack.as_str())?;
    if bracket(space.rack).is_some() {
        // It has no side rails, so the strip takes a unit.
        let level = gear("pdu-1u")?;
        let ru = space.lowest_free(&level.slot(1, level.span))?;
        let id = mount_new(document, level, rack.as_str(), &level.slot(ru, level.span)).ok()?;
        document.devices.update(id.as_str(), |d| d.power_feed = Some(PowerFeed::from(feed)));
        return Some(id);
    }
    let slot = [Side::Rear, Side::Front].into_iter().find_map(|side| {
        let slot = Slot { side, width: crate::Width::Full, ..strip.slot(1, strip.span) };
        space.nearest_free_rail(&slot, 1, None)
    })?;
    let id = mount_new(document, strip, rack.as_str(), &slot).ok()?;
    document.devices.update(id.as_str(), |d| d.power_feed = Some(PowerFeed::from(feed)));
    Some(id)
}

/// Applies every safe fix among the suggestions. Returns how many objects
/// changed.
pub fn apply_safe_fixes(document: &mut Document, suggestions: &[Suggestion], unit: LengthUnit) -> usize {
    suggestions
        .iter()
        .filter_map(|s| s.fix.as_ref())
        .filter(|f| f.is_safe())
        .map(|f| f.apply(document, unit))
        .sum()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    /// The same for the same suggestion each time, so a list can keep its place.
    pub id: String,
    pub severity: Severity,
    pub topic: Topic,
    pub title: String,
    pub detail: String,
    pub fix: Option<Fix>,
    /// Other ways to settle it, where it is for a person to say which is true.
    pub ways: Vec<Fix>,
    /// Where to look.
    pub rack: Option<Id>,
    pub objects: Vec<Id>,
    /// What to do about it, for a task. Empty where there is nothing to do.
    pub to_do: String,
    /// How many things it speaks for, which can be more than it points at.
    pub count: usize,
}

impl Suggestion {
    /// Whether there is anything to do about it.
    pub fn is_to_do(&self) -> bool {
        self.severity != Severity::Good
    }

    /// Whether it is about this very thing, and not about whatever it is true of.
    pub fn is_about(&self, id: &Id) -> bool {
        self.id.contains(id.as_str())
    }
}

/// A name, cut where it is too long for a line. Names can come from files, and be any length.
pub fn short(name: &str) -> String {
    const MOST: usize = 32;
    let name = name.trim();
    if name.chars().count() <= MOST {
        return name.to_owned();
    }
    let cut: String = name.chars().take(MOST - 1).collect();
    // Between two words, unless that would leave too little.
    let cut = match cut.rsplit_once(' ') {
        Some((words, _)) if words.chars().count() >= MOST / 2 => words,
        _ => cut.trim_end(),
    };
    format!("{}…", cut.trim_end_matches([',', '-', ' ']))
}

/// "SW-1", "SW-1 and SW-2", or how many when they are more.
pub fn names(names: &[String], many: &str) -> String {
    match names {
        [] => "it".into(),
        [one] => short(one),
        [one, two] => format!("{} and {}", short(one), short(two)),
        more => format!("{} {many}", more.len()),
    }
}

/// Whether that a suggestion is not there means that there is nothing to do. Some have
/// nothing to go by once a number they compare with has been taken away.
pub fn is_settled(document: &Document, reports: &[RackReport], id: &str) -> bool {
    let of = |report: &&RackReport| id.contains(report.rack.as_str());
    if id.starts_with("pdu-") {
        return reports.iter().find(of).is_none_or(|r| !r.power.strips.is_empty());
    }
    if id.starts_with("depth-") {
        return reports.iter().find(of).is_none_or(|r| r.budget.depth_mm.is_some());
    }
    if let Some(unit) = id.strip_prefix("trip-").or_else(|| id.strip_prefix("overload-")) {
        let rated = |unit_id: &Id, load: &Load| !unit.ends_with(unit_id.as_str()) || load.rated.is_some();
        return reports.iter().all(|r| {
            r.power.strips_and_switches().all(|s| rated(&s.strip, &s.load))
                && r.power.ups.iter().all(|u| u.units.iter().all(|id| rated(id, &u.load)))
        });
    }
    id != "runs-not-drawn" || !document.links.is_empty()
}

/// What the person is looking at.
#[derive(Clone, Copy, Debug, Default)]
pub struct Focus<'a> {
    pub rack: Option<&'a str>,
    pub device: Option<&'a str>,
}

/// Collects suggestions with little ceremony.
struct List(Vec<Suggestion>);

impl List {
    fn add(
        &mut self,
        severity: Severity,
        topic: Topic,
        id: String,
        title: String,
        detail: String,
        to_do: String,
    ) -> &mut Suggestion {
        let (fix, ways, rack, objects) = (None, Vec::new(), None, Vec::new());
        let at = self.0.len();
        self.0.push(Suggestion {
            id,
            severity,
            topic,
            title,
            detail,
            fix,
            ways,
            rack,
            objects,
            to_do,
            count: 1,
        });
        &mut self.0[at]
    }
}

pub(crate) fn suggest(
    fleet: &Fleet,
    reports: &[RackReport],
    findings: &[Finding],
    comparison: &Comparison,
    lanes: &Lanes,
    focus: Focus,
) -> Vec<Suggestion> {
    let mut list = List(Vec::new());
    for report in reports {
        capacity(&mut list, fleet, report);
        power(&mut list, fleet, report);
        airflow(&mut list, fleet, report);
    }
    feeds(&mut list, fleet, reports);
    cabling(&mut list, fleet, findings, comparison, lanes);
    in_focus(&mut list, fleet, reports, focus);
    if list.0.is_empty() {
        let detail = "There is nothing to suggest right now.".into();
        list.add(
            Severity::Good,
            Topic::Capacity,
            "clean".into(),
            "The racks look sound".into(),
            detail,
            String::new(),
        );
    }
    list.0.sort_by(|a, b| a.severity.cmp(&b.severity).then_with(|| a.title.cmp(&b.title)));
    list.0
}

fn is_are(count: usize, one: &str) -> String {
    format!("{} {}", plural(count, one), if count == 1 { "is" } else { "are" })
}

/// What to call some units.
fn called(fleet: &Fleet, units: &[Id], many: &str) -> String {
    names(&units.iter().map(|id| fleet.name(id).to_owned()).collect::<Vec<_>>(), many)
}

/// "a cable", or how many.
fn cables(count: usize) -> String {
    if count == 1 { "a cable".into() } else { format!("{count} cables") }
}

fn rack_name<'a>(fleet: &Fleet<'a>, id: &Id) -> &'a str {
    fleet.document.racks.get(id.as_str()).map_or("a rack", |r| r.name.as_str())
}

fn capacity(list: &mut List, fleet: &Fleet, report: &RackReport) {
    let (id, budget) = (&report.rack, &report.budget);
    let name = rack_name(fleet, id);
    let rack = fleet.document.racks.get(id.as_str());
    let wall = rack.is_some_and(on_wall);
    let over = [
        (budget.over_watts(), "power", kilowatts(budget.watts), budget.max_watts.map(kilowatts)),
        (budget.over_weight(), "weight", kilos(budget.weight_kg), budget.max_weight_kg.map(kilos)),
    ];
    for (_, what, used, cap) in over.into_iter().filter(|(over, ..)| *over) {
        let cap = cap.unwrap_or_default();
        let detail = match wall && what == "weight" {
            true => format!(
                "It hangs on a wall with {used} of gear in it, and may hold {cap}. Move heavy gear to a rack on the floor."
            ),
            false => format!("It holds {used} and its cap is {cap}."),
        };
        list.add(
            Severity::Error,
            Topic::Capacity,
            format!("{what}-cap-{id}"),
            format!("{name} is over its {what} cap"),
            detail,
            format!("Bring {} under its {what} cap", short(name)),
        )
        .rack = Some(id.clone());
    }
    if wall && budget.max_weight_kg.is_none() && budget.weight_kg > 0. {
        let detail = format!(
            "{name} hangs on a wall with {} of gear in it. Give it a weight cap, and NexMap says when it is too much. The rack's maker and the wall set it.",
            kilos(budget.weight_kg)
        );
        let title = "What the wall can hold is not known".into();
        let s = list.add(
            Severity::Info,
            Topic::Inventory,
            format!("wall-weight-{id}"),
            title,
            detail,
            format!("Find out how much weight the wall holds for {}", short(name)),
        );
        s.rack = Some(id.clone());
    }
    let behind: Vec<Id> = fleet
        .gear_in(id.as_str())
        .iter()
        .filter(|d| Slot::of(d).side == Side::Rear && Slot::of(d).fixing == Fixing::Rack)
        .map(|d| d.id.clone())
        .collect();
    if rack.is_some_and(is_shut_behind) && !behind.is_empty() {
        let detail = format!(
            "{name} is screwed flat to the wall, so {} on its rear cannot be reached. Move it to the front, or choose a cabinet that swings out.",
            plural(behind.len(), "unit")
        );
        let title = "Gear behind a wall cabinet".into();
        let s = list.add(
            Severity::Warn,
            Topic::Capacity,
            format!("wall-rear-{id}"),
            title,
            detail,
            format!("Move {} from the rear of {}", called(fleet, &behind, "units"), short(name)),
        );
        s.count = behind.len();
        (s.rack, s.objects) = (Some(id.clone()), behind);
    }
    if let Some(rack) = rack {
        hanging(list, fleet, rack);
    }
    let Some(depth) = budget.depth_mm else { return };
    let flat = rack.is_some_and(|r| bracket(r).is_some());
    if !budget.too_deep.is_empty() {
        let detail =
            format!("{name}: {} deeper than its {depth:.0} mm.", is_are(budget.too_deep.len(), "unit"));
        let s = list.add(
            Severity::Warn,
            Topic::Capacity,
            format!("depth-{id}"),
            match (flat, wall) {
                (true, _) => "Gear reaches past its bracket",
                (_, true) => "Gear deeper than the wall cabinet",
                _ => "Gear deeper than the rack",
            }
            .into(),
            detail,
            format!(
                "Find more depth for {} than {} has",
                called(fleet, &budget.too_deep, "units"),
                short(name)
            ),
        );
        s.count = budget.too_deep.len();
        (s.rack, s.objects) = (Some(id.clone()), budget.too_deep.clone());
    }
    if let Some((front, rear)) = budget.deep_pairs.first() {
        let detail = format!(
            "{name}: {} and {} share a unit but do not fit its {depth:.0} mm together.",
            fleet.name(front),
            fleet.name(rear)
        );
        let title = "Front and rear gear too deep together".into();
        let s = list.add(
            Severity::Warn,
            Topic::Capacity,
            format!("depth-pair-{id}"),
            title,
            detail,
            format!(
                "Make room for {} and {} back to back",
                short(fleet.name(front)),
                short(fleet.name(rear))
            ),
        );
        s.rack = Some(id.clone());
        s.objects = budget.deep_pairs.iter().flat_map(|(a, b)| [a.clone(), b.clone()]).collect();
    }
    // Silence would read as "it fits".
    let unknown = fleet.gear_in(id.as_str()).iter().filter(|d| {
        Slot::of(d).fixing == Fixing::Rack && is_full_depth(&d.device_type) && positive(d.depth_mm).is_none()
    });
    let unknown: Vec<_> = unknown.copied().collect();
    if !unknown.is_empty() {
        let known = unknown.iter().filter(|d| known_depth(d).is_some()).count();
        let detail = if known > 0 {
            format!("{name}: {} a model with a known depth.", is_are(known, "unit"))
        } else {
            format!("{name}: add a depth to check them against its {depth:.0} mm.")
        };
        let title = format!("Depth not checked for {}", plural(unknown.len(), "unit"));
        let units: Vec<Id> = unknown.iter().map(|d| d.id.clone()).collect();
        let to_do = format!("Fill in the depth of {}", called(fleet, &units, "units"));
        let s =
            list.add(Severity::Info, Topic::Inventory, format!("depth-unchecked-{id}"), title, detail, to_do);
        s.fix = (known > 0).then_some(Fix::FillDepths);
        s.count = unknown.len();
        (s.rack, s.objects) = (Some(id.clone()), unknown.iter().map(|d| d.id.clone()).collect());
    }
}

/// Nearer the floor than this, ports are out of sight and warm air has nowhere to go.
const NEAR_FLOOR_MM: f64 = 300.;
/// Higher than this, nobody standing on the floor looks down on a port.
const EYES_MM: f64 = 1800.;

/// What is wrong with how gear hangs in a vertical bracket. Only what is known counts: a
/// height somebody measured, a depth and an airflow somebody gave.
fn hanging(list: &mut List, fleet: &Fleet, rack: &Rack) {
    let Some(facing) = bracket(rack) else { return };
    let (id, name) = (&rack.id, rack.name.as_str());
    let gear = fleet.gear_in(id.as_str());
    let some = |which: &dyn Fn(&Device, &Slot) -> bool| -> Vec<Id> {
        gear.iter().filter(|d| which(d, &Slot::of(d))).map(|d| d.id.clone()).collect()
    };
    let who = |units: &[Id]| match units {
        [one] => fleet.name(one).to_owned(),
        more => plural(more.len(), "unit"),
    };
    let mut say = |key: &str, title: &str, detail: String, to_do: String, units: Vec<Id>| {
        let s = list.add(Severity::Warn, Topic::Capacity, format!("{key}-{id}"), title.into(), detail, to_do);
        s.count = units.len();
        (s.rack, s.objects) = (Some(id.clone()), units);
    };
    let loose = some(&|_, s| s.fixing == Fixing::Rail || s.side == Side::Rear);
    if !loose.is_empty() {
        let detail = format!(
            "{name} holds gear by its front and has no side rails, so {} would have nothing to hang on. Move it to the front.",
            who(&loose)
        );
        say(
            "bracket-loose",
            "Gear that a bracket cannot hold",
            detail,
            format!("Move {} to the front of {}", called(fleet, &loose, "units"), short(name)),
            loose,
        );
    }
    // Where it hangs is a guess until somebody has measured it.
    if rack.floor_mm.is_none_or(|mm| !mm.is_finite() || mm < 0.) {
        return;
    }
    let (low, high) = (lift(rack), lift(rack) + bracket_length(rack));
    let ports = some(&|d, s| s.fixing == Fixing::Rack && !d.interfaces.is_empty());
    if facing == Facing::Up && high > EYES_MM && !ports.is_empty() {
        let detail = format!(
            "The ports in {name} face up, {} above the floor. Hang it lower, or turn it so that they face down.",
            millimetres(high)
        );
        say(
            "bracket-reach",
            "Ports nobody can see from the floor",
            detail,
            format!("Hang {} lower, or turn it", short(name)),
            ports,
        );
    } else if facing == Facing::Down && low < NEAR_FLOOR_MM && !ports.is_empty() {
        let detail = format!(
            "The ports in {name} face down, {} above the floor. Hang it higher, or turn it so that they face up.",
            millimetres(low)
        );
        say(
            "bracket-reach",
            "Ports nobody can reach",
            detail,
            format!("Hang {} higher, or turn it", short(name)),
            ports,
        );
    }
    if facing.is_sideways() {
        return;
    }
    // The lowest edge of a unit: its rear when it faces up, and its front when it faces down.
    let edge = |s: &Slot| match facing {
        Facing::Up => s.depth_mm.map(|deep| high - deep),
        _ => Some(low),
    };
    let under = some(&|_, s| s.fixing == Fixing::Rack && edge(s).is_some_and(|mm| mm < 0.));
    if !under.is_empty() {
        let detail = format!(
            "{name} has its top edge {} above the floor, and {} hangs down farther than that. Hang it higher.",
            millimetres(high),
            who(&under)
        );
        say("bracket-floor", "Gear reaches the floor", detail, format!("Hang {} higher", short(name)), under);
    }
    let down = if facing == Facing::Up { Airflow::FrontToRear } else { Airflow::RearToFront };
    let blows = some(&|d, s| {
        s.fixing == Fixing::Rack
            && d.airflow.as_ref() == Some(&down)
            && edge(s).is_some_and(|mm| (0. ..NEAR_FLOOR_MM).contains(&mm))
    });
    if !blows.is_empty() {
        let detail = format!(
            "The fans of {} in {name} blow straight at the floor, less than {} below. Hang it higher or turn it round.",
            who(&blows),
            millimetres(NEAR_FLOOR_MM)
        );
        say(
            "bracket-air",
            "Warm air blows at the floor",
            detail,
            format!("Hang {} clear of the floor, or turn it", short(name)),
            blows,
        );
    }
}

fn power(list: &mut List, fleet: &Fleet, report: &RackReport) {
    let (id, power) = (&report.rack, &report.power);
    let name = rack_name(fleet, id);
    // A bracket has room for one only among its units.
    let room = || {
        fleet.document.racks.get(id.as_str()).is_none_or(|r| {
            let level = gear("pdu-1u").map(|g| g.slot(1, g.span));
            let space = Space::new(r, fleet.gear_in(id.as_str()).iter().copied());
            bracket(r).is_none() || level.is_some_and(|slot| space.lowest_free(&slot).is_some())
        })
    };
    // Why there is no score, whether nobody has planned its power or the last strip is gone.
    if power.is_open() {
        let mut detail =
            format!("{name}: add one to see what hangs on which feed, and what a failure stops.");
        let unsaid = fleet.gear_in(id.as_str()).iter().find(|d| is_rack_ups(d) && !carries_a_feed(d));
        if let Some(ups) = unsaid {
            detail += &format!(" Or say which feed {} carries.", short(&ups.name));
        }
        let to_do = format!("Add a power strip to {}", short(name));
        let id_of = format!("pdu-none-{id}");
        let s = list.add(Severity::Info, Topic::Power, id_of, "No power strip yet".into(), detail, to_do);
        s.fix = room().then(|| Fix::AddStrip { rack: id.clone(), feed: Feed::A });
        s.rack = Some(id.clone());
    }
    // A rack with no strip drawn does not model its power that far.
    for feed in Feed::BOTH.into_iter().filter(|_| !power.strips.is_empty()) {
        let coverage = power.coverage(feed);
        let (cords, units) = (coverage.cords, coverage.units.len());
        let (key, title, detail, to_do) = if cords == 0 {
            continue;
        } else if coverage.strips == 0 {
            let need = if units == 1 { "needs" } else { "need" };
            let detail = format!(
                "{name}: {} {need} a cord on feed {feed}, but none of its PDUs is on it.",
                plural(units, "unit")
            );
            (
                "missing",
                format!("No PDU on feed {feed}"),
                detail,
                format!("Add a PDU on feed {feed} to {}", short(name)),
            )
        } else if cords > coverage.outlets {
            let mut detail = format!(
                "{name}: {} on feed {feed} and {} for them.",
                plural(cords, "cord"),
                plural(coverage.outlets, "outlet")
            );
            let mut to_do = format!("Add outlets on feed {feed} to {}", short(name));
            // What costs nothing comes first.
            if let moved @ 1.. = power.could_move(feed) {
                let (has, takes) = if moved == 1 { ("has", "it takes") } else { ("have", "they take") };
                detail += &format!(
                    " {} {has} one supply, and {takes} a free outlet on feed {} without a new strip.",
                    plural(moved, "device"),
                    feed.other()
                );
                to_do =
                    format!("Move {} in {} to feed {}", plural(moved, "device"), short(name), feed.other());
            }
            ("outlets", format!("Feed {feed} is short of outlets"), detail, to_do)
        } else {
            continue;
        };
        let s =
            list.add(Severity::Warn, Topic::Power, format!("pdu-{key}-{id}-{feed}"), title, detail, to_do);
        s.fix = room().then(|| Fix::AddStrip { rack: id.clone(), feed });
        (s.rack, s.objects) = (Some(id.clone()), coverage.units);
    }

    // It is there to have two, and says nothing itself when one is missing.
    for (switch, (own, on)) in &power.inputs {
        let there = match on {
            [true, false] => Feed::A,
            [false, true] => Feed::B,
            _ => continue,
        };
        let missing = there.other();
        let s = list.add(
            Severity::Warn,
            Topic::Power,
            format!("input-{switch}"),
            match fleet.device(switch).map_or(0, |d| crate::parts::supplies_of(d).len()) {
                0 | 1 => format!("{own} has only one input"),
                n => format!("Only one of the {n} inputs of {own} has power"),
            },
            format!("{name}: it is on feed {there} alone, and goes dark with it."),
            match power.waits_on(switch).contains(&missing) {
                true => format!("Give the second input of {} an outlet on feed {missing}", short(own)),
                false => format!("Plug the second input of {} into feed {missing}", short(own)),
            },
        );
        (s.rack, s.objects) = (Some(id.clone()), vec![switch.clone()]);
    }

    for strip in power.strips_and_switches() {
        let on = format!("a rating of {} ({})", kilowatts(strip.load.rated.unwrap_or(0.)), strip.rating);
        source(list, id, name, &strip.name, std::slice::from_ref(&strip.strip), &strip.load, "trip", &on);
    }
    for ups in &power.ups {
        let on = format!("{} of UPS output", kilowatts(ups.load.rated.unwrap_or(0.)));
        source(list, id, name, &ups.names.join(" + "), &ups.units, &ups.load, "overload", &on);
    }
}

/// Weighs one strip, or the UPS units on one feed, against its rating.
#[allow(clippy::too_many_arguments)]
fn source(
    list: &mut List,
    rack: &Id,
    rack_name: &str,
    name: &str,
    units: &[Id],
    load: &Load,
    verb: &str,
    on: &str,
) {
    let (Some(rated), Some(first)) = (load.rated, units.first()) else { return };
    let other = load.feed.other();
    let one = units.len() == 1;
    let s = if one { "s" } else { "" };
    let share = |watts: f64| percent(watts, rated);
    let (severity, key, title, detail) = match load.state() {
        LoadState::Unrated | LoadState::Fine => return,
        LoadState::Over => (
            Severity::Error,
            "over",
            format!(
                "{name} {} over {} rating",
                if one { "is" } else { "are" },
                if one { "its" } else { "their" }
            ),
            format!("{rack_name}: {} against {on}.", kilowatts(load.normal)),
        ),
        LoadState::FailsOnFailure => (
            Severity::Warn,
            "failover",
            format!("{name} {verb}{s} if feed {other} fails"),
            format!("{rack_name}: {} lands on it, against {on}.", kilowatts(load.failover)),
        ),
        LoadState::High => (
            Severity::Info,
            "80",
            format!("{name} run{s} past 80%"),
            format!(
                "{rack_name}: {} of {on}. Many electrical codes cap a continuous load at 80%.",
                share(load.normal)
            ),
        ),
        LoadState::HighOnFailure => (
            Severity::Info,
            "80",
            format!("{name} run{s} past 80% if feed {other} fails"),
            format!(
                "{rack_name}: {} of {on}. Many electrical codes cap a continuous load at 80%.",
                share(load.failover)
            ),
        ),
    };
    let to_do = match load.state() {
        LoadState::FailsOnFailure => format!("Take load off {}, in case feed {other} fails", short(name)),
        LoadState::High | LoadState::HighOnFailure => format!("Keep {} under 80%", short(name)),
        _ => format!("Take load off {}", short(name)),
    };
    let s = list.add(severity, Topic::Power, format!("{verb}-{key}-{first}"), title, detail, to_do);
    (s.rack, s.objects) = (Some(rack.clone()), units.to_vec());
}

fn feeds(list: &mut List, fleet: &Fleet, reports: &[RackReport]) {
    let mut uneven: Vec<(&Id, f64)> = Vec::new();
    for report in reports {
        let gear = fleet.gear_in(report.rack.as_str());
        let imbalance = report.power.balance(gear).imbalance();
        // Only worth raising where moving a cord would help.
        if imbalance >= 0.25 && !plan_balance(gear, &report.power).moves.is_empty() {
            uneven.push((&report.rack, imbalance));
        }
    }
    if let Some((worst, imbalance)) = uneven.iter().rev().max_by(|a, b| a.1.total_cmp(&b.1)) {
        let more = match uneven.len() - 1 {
            0 => String::new(),
            n => {
                let others: Vec<String> = uneven
                    .iter()
                    .filter(|(id, _)| id != worst)
                    .map(|(id, _)| rack_name(fleet, id).to_owned())
                    .collect();
                let told = match others.as_slice() {
                    [a, b, _, ..] => format!("{}, {} and {}", short(a), short(b), plural(n - 2, "other")),
                    few => names(few, "racks"),
                };
                format!(" So {} {told}.", if n == 1 { "is" } else { "are" })
            }
        };
        let detail = format!(
            "Feeds A and B in {} are {} apart.{more}",
            rack_name(fleet, worst),
            percent(*imbalance, 1.)
        );
        let s = list.add(
            Severity::Warn,
            Topic::Power,
            "power-imbalance".into(),
            "Uneven power feeds".into(),
            detail,
            match uneven.len() {
                1 => format!("Balance the power feeds of {}", short(rack_name(fleet, worst))),
                n => format!("Balance the power feeds of {n} racks"),
            },
        );
        s.fix = Some(Fix::BalanceFeeds);
        s.count = uneven.len();
        (s.rack, s.objects) = (Some((*worst).clone()), uneven.iter().map(|(id, _)| (*id).clone()).collect());
    }
    // As the test of a feed has it, so the two never disagree.
    let (mut single, mut few) = (Vec::new(), Vec::new());
    // The score beside it is of one rack, and this is of all of them, so it says how many.
    let (mut single_in, mut few_in) = (BTreeSet::new(), BTreeSet::new());
    for (i, report) in reports.iter().enumerate() {
        let full = report.power.today().full_switches();
        let mut without: Vec<Id> = Vec::new();
        for (device, reason) in report.power.at_risk() {
            // It would be in the switch, if that had an outlet left.
            if reason == DarkReason::SingleCorded && full.is_some() {
                without.push(device);
                continue;
            }
            let (on, racks) = match reason {
                DarkReason::SingleCorded | DarkReason::OneFeed => (&mut single, &mut single_in),
                DarkReason::TooFewSupplies => (&mut few, &mut few_in),
                _ => continue,
            };
            on.push(device);
            racks.insert(i);
        }
        if let Some(switch) = full.filter(|_| !without.is_empty()) {
            let (has, goes) = if without.len() == 1 { ("has", "it goes") } else { ("have", "they go") };
            let s = list.add(
                Severity::Warn,
                Topic::Power,
                format!("switch-full-{}", report.rack),
                format!("{} {has} no outlet in {switch}", plural(without.len(), "device")),
                format!(
                    "{}: all of its outlets are taken, so {goes} dark with one feed.",
                    rack_name(fleet, &report.rack)
                ),
                format!("Give {} an outlet in a transfer switch", called(fleet, &without, "devices")),
            );
            (s.count, s.rack, s.objects) = (without.len(), Some(report.rack.clone()), without);
        }
    }
    let waiting: Vec<Id> = reports.iter().flat_map(|r| r.power.until_built()).collect();
    if !waiting.is_empty() {
        let hangs = if waiting.len() == 1 { "hangs" } else { "hang" };
        let s = list.add(
            Severity::Warn,
            Topic::Power,
            "not-in-use".into(),
            format!("{} {hangs} on power that is not in use", plural(waiting.len(), "device")),
            "What is planned or out of use gives no power. Until it is in use, this gear is off, or a failure can stop it.".into(),
            format!("Plug {} into something that is in use", called(fleet, &waiting, "devices")),
        );
        (s.count, s.objects) = (waiting.len(), waiting);
    }
    let several = reports.len() > 1;
    let of = |n: usize, racks: &BTreeSet<usize>| match (racks.len(), racks.first()) {
        (1, Some(one)) if several => {
            format!("{} in {}", plural(n, "device"), rack_name(fleet, &reports[*one].rack))
        }
        (0 | 1, _) => plural(n, "device"),
        (racks, _) => format!("{} in {racks} racks", plural(n, "device")),
    };
    if !single.is_empty() {
        let title = format!("{} on one power feed", of(single.len(), &single_in));
        let to_do = format!("Give {} a second power feed", called(fleet, &single, "devices"));
        let detail = match single.len() {
            1 => "It goes dark if its feed fails.",
            _ => "They go dark if their feed fails.",
        };
        let s = list.add(Severity::Warn, Topic::Power, "single-corded".into(), title, detail.into(), to_do);
        (s.count, s.objects) = (single.len(), single);
    }
    if !few.is_empty() {
        let need = if few.len() == 1 { "needs" } else { "need" };
        let title = format!("{} {need} more than one feed gives", of(few.len(), &few_in));
        let to_do = format!("Give {} enough supplies for one feed to fail", called(fleet, &few, "devices"));
        let detail = "Too few of its supplies are left if a feed fails.".into();
        let s = list.add(Severity::Warn, Topic::Power, "few-supplies".into(), title, detail, to_do);
        (s.count, s.objects) = (few.len(), few);
    }
}

fn airflow(list: &mut List, fleet: &Fleet, report: &RackReport) {
    let (odd, front_to_rear) = against_the_airflow(fleet.gear_in(report.rack.as_str()));
    if odd.is_empty() {
        return;
    }
    let blow = if odd.len() == 1 { "blows" } else { "blow" };
    let way = if front_to_rear { "front to rear" } else { "rear to front" };
    let title = format!("{} {blow} the wrong way", plural(odd.len(), "device"));
    let name = rack_name(fleet, &report.rack);
    let detail = format!("The rest of {name} blows {way}, so hot air reaches the intake of its neighbours.");
    let s = list.add(
        Severity::Warn,
        Topic::Capacity,
        format!("airflow-{}", report.rack),
        title,
        detail,
        format!("Make the air in {} blow one way", short(name)),
    );
    s.count = odd.len();
    (s.rack, s.objects) = (Some(report.rack.clone()), odd.iter().map(|d| d.id.clone()).collect());
}

fn cabling(list: &mut List, fleet: &Fleet, findings: &[Finding], comparison: &Comparison, lanes: &Lanes) {
    use Severity::*;
    use Topic::Cabling;
    let rack_of = |id: &Id| fleet.device(id).and_then(|d| d.rack_id.clone());

    for fill in lanes.fill.iter().filter(|f| f.is_over()) {
        let units = fleet.device(&fill.manager).map(|d| Slot::of(d).units()).unwrap_or_default();
        let detail = format!(
            "{} at {units} holds {} and has room for about {}.",
            fleet.name(&fill.manager),
            plural(fill.cords, "cord"),
            fill.capacity.unwrap_or(0)
        );
        let s = list.add(
            Warn,
            Cabling,
            format!("manager-full-{}", fill.manager),
            "Cable manager too full".into(),
            detail,
            format!("Take cords out of {}", short(fleet.name(&fill.manager))),
        );
        (s.rack, s.objects) = (rack_of(&fill.manager), vec![fill.manager.clone()]);
    }
    if let Some((device, cords)) = lanes.unmanaged.first() {
        let more = match lanes.unmanaged.len() - 1 {
            0 => String::new(),
            n => format!(" The same goes for {n} more."),
        };
        let busy: Vec<Id> = lanes.unmanaged.iter().map(|(id, _)| id.clone()).collect();
        let to_do = format!("Add a cable manager near {}", called(fleet, &busy, "devices"));
        let detail = format!(
            "{} has {cords} cords and no cable manager within {MANAGER_REACH}U.{more}",
            fleet.name(device)
        );
        let s = list.add(
            Info,
            Cabling,
            "unmanaged".into(),
            "Busy gear without a cable manager".into(),
            detail,
            to_do,
        );
        s.count = lanes.unmanaged.len();
        (s.rack, s.objects) = (rack_of(device), lanes.unmanaged.iter().map(|(id, _)| id.clone()).collect());
    }

    let lengths = crate::cabling::Lengths::new(fleet, LengthUnit::default());
    let missing = fleet.document.rack_cables.iter().filter(|c| c.length_ft.is_none());
    let (apart, missing): (Vec<_>, Vec<_>) = missing.partition(|c| is_between(fleet, c));
    if !apart.is_empty() {
        let title = format!("{} between rooms without a length", plural(apart.len(), "cable"));
        let detail = "The drawing cannot tell how far apart the rooms are. Measure the way each cable takes, and type its length.";
        let s = list.add(
            Info,
            Cabling,
            "between-lengths".into(),
            title,
            detail.into(),
            format!("Measure {} between rooms", cables(apart.len())),
        );
        (s.count, s.objects) = (apart.len(), apart.iter().map(|c| c.id.clone()).collect());
    }
    // Of one that goes to a phone or a camera nobody can tell, and it is no fault.
    let missing: Vec<_> =
        missing.into_iter().filter(|c| lengths.between(&c.a_end, &c.b_end).is_some()).collect();
    if !missing.is_empty() {
        let title = format!("{} without a length", plural(missing.len(), "cable"));
        let detail = "NexMap can estimate them from where the gear sits.";
        let s = list.add(
            Info,
            Cabling,
            "missing-lengths".into(),
            title,
            detail.into(),
            format!("Fill in the length of {}", cables(missing.len())),
        );
        s.count = missing.len();
        (s.fix, s.objects) = (Some(Fix::FillLengths), missing.iter().map(|c| c.id.clone()).collect());
    }

    let (misfits, findings): (Vec<&Finding>, Vec<&Finding>) = findings.iter().partition(|f| f.code == MISFIT);
    let (notes, findings): (Vec<&Finding>, Vec<&Finding>) =
        findings.into_iter().partition(|f| NOTES.contains(&f.code));
    noted(list, fleet, &notes);
    if let Some(first) = misfits.first() {
        let wrong: Vec<Id> = misfits.iter().flat_map(|f| f.objects.clone()).collect();
        let title = format!(
            "{} ports that do not fit",
            if wrong.len() == 1 { "1 cable joins".into() } else { format!("{} cables join", wrong.len()) }
        );
        let s = list.add(
            Error,
            Cabling,
            "cable-misfits".into(),
            title,
            first.message.clone(),
            format!("Find ports that fit for {}", cables(wrong.len())),
        );
        s.count = wrong.len();
        (s.fix, s.objects) = (Some(Fix::RemoveCables(wrong.clone())), wrong);
    }

    let (vlans, findings): (Vec<&Finding>, Vec<&Finding>) =
        findings.into_iter().partition(|f| f.code == checks::OTHER_VLAN);
    if let Some(first) = vlans.first() {
        let wanting: Vec<Id> = vlans.iter().flat_map(|f| f.objects.clone()).collect();
        let (title, more) = match vlans.len() {
            1 => ("1 cable ends in another VLAN".to_owned(), String::new()),
            n => (format!("{n} cables end in another VLAN"), format!(" The same goes for {} more.", n - 1)),
        };
        let detail = format!(
            "{}{more} Taking the VLAN along sets the port of the switch to it, in place of what it has now. \
             Where the other VLAN is meant, choose the cable and say so.",
            first.message
        );
        let to_do = format!("Set the right VLAN for {}", cables(vlans.len()));
        let s = list.add(Warn, Cabling, OTHER_VLAN.into(), title, detail, to_do);
        s.count = vlans.len();
        (s.fix, s.objects) = (Some(Fix::TakeAlong(wanting.clone())), wanting);
    }

    let (unsaid, findings): (Vec<&Finding>, Vec<&Finding>) =
        findings.into_iter().partition(|f| f.code == checks::NO_VLAN);
    if let Some(first) = unsaid.first() {
        let wanting: Vec<Id> = unsaid.iter().flat_map(|f| f.objects.clone()).collect();
        let (title, more) = match unsaid.len() {
            1 => ("1 cable is in a port that names no VLAN".to_owned(), String::new()),
            n => {
                let more = format!(" The same goes for {} more.", n - 1);
                (format!("{n} cables are in ports that name no VLAN"), more)
            }
        };
        let detail =
            format!("{}{more} Taking the VLAN along sets the port of the switch to it.", first.message);
        let to_do = format!("Set the VLAN for {}", cables(unsaid.len()));
        let s = list.add(Warn, Cabling, NO_VLAN.into(), title, detail, to_do);
        s.count = unsaid.len();
        (s.fix, s.objects) = (Some(Fix::TakeAlong(wanting.clone())), wanting);
    }

    let (dark, findings): (Vec<&Finding>, Vec<&Finding>) =
        findings.into_iter().partition(|f| f.code == checks::NO_POWER);
    for finding in dark {
        cable_power(list, fleet, finding, Warn);
    }

    if let Some(first) = findings.first() {
        let title = format!("{} to review", plural(findings.len(), "cabling issue"));
        let s = list.add(
            Warn,
            Cabling,
            "cabling-issues".into(),
            title,
            first.message.clone(),
            format!(
                "Review {}",
                if findings.len() == 1 {
                    "a cabling issue".into()
                } else {
                    format!("{} cabling issues", findings.len())
                }
            ),
        );
        (s.count, s.objects) = (findings.len(), first.objects.clone());
    }

    if let Some((link, _)) = comparison.not_cabled.first() {
        let ends = fleet.document.links.get(link.as_str());
        let ends = ends.map_or(String::new(), |l| {
            format!("{} to {}: ", fleet.name(&l.source_id), fleet.name(&l.target_id))
        });
        let count = comparison.not_cabled.len();
        let title = match count {
            1 => "1 link across the design has no cabling".into(),
            n => format!("{n} links across the design have no cabling"),
        };
        let detail =
            format!("{ends}the diagram joins them but no run of cables does. Patch it, or remove the link.");
        // The devices at its ends, since the racks show no links.
        let link = fleet.document.links.get(link.as_str());
        let to_do = match link.filter(|_| count == 1) {
            Some(l) => {
                format!("Patch {} to {}", short(fleet.name(&l.source_id)), short(fleet.name(&l.target_id)))
            }
            None => format!("Patch {count} links of the diagram"),
        };
        let s = list.add(Warn, Cabling, UNCABLED.into(), title, detail, to_do);
        s.count = count;
        s.objects = link.map(|l| vec![l.source_id.clone(), l.target_id.clone()]).unwrap_or_default();
    }
    let port = |at: &nexmap_model::PortRef| {
        let port = fleet.device(&at.device_id).and_then(|d| d.interface(at.iface_id.as_str()));
        format!("{} {}", fleet.name(&at.device_id), port.map_or("", |p| &p.name))
    };
    let (elsewhere, left_over) = (&comparison.elsewhere, &comparison.left_over);
    let count = elsewhere.len() + left_over.len();
    if count > 0 {
        let (title, to_do) = match count {
            1 => {
                ("1 link goes to another device than its cable".to_owned(), "Settle where 1 link goes".into())
            }
            n => (
                format!("{n} links go to other devices than their cables"),
                format!("Settle where {n} links go"),
            ),
        };
        let what = match elsewhere.first() {
            Some((_, run)) => format!("The cable in {} goes to {}.", port(&run.a), port(&run.b)),
            None => "The cable in its port has another link already, so one of the two is too many.".into(),
        };
        let waits = elsewhere
            .iter()
            .find(|(_, run)| fleet.device(&run.b.device_id).is_some_and(crate::gear::is_parked));
        let how = match waits {
            Some((_, run)) => format!(
                " {} is not on the diagram yet. When you add it, the link goes along.",
                fleet.name(&run.b.device_id)
            ),
            None => " The list says for each of them what to do.".into(),
        };
        let s = list.add(Warn, Cabling, OTHER_DEVICES.into(), title, what + &how, to_do);
        s.count = count;
        s.objects = elsewhere.iter().flat_map(|(_, run)| run.cables.clone()).collect();
        for (link, _) in left_over {
            let link = fleet.document.links.get(link.as_str());
            s.objects.extend(link.into_iter().flat_map(|l| [l.source_id.clone(), l.target_id.clone()]));
        }
    }
    if let Some((_, run)) = comparison.moved.first() {
        let count = comparison.moved.len();
        let (title, to_do) = match count {
            1 => (
                "1 link is drawn on other ports than its cable".to_owned(),
                "Settle the ports of 1 link".into(),
            ),
            n => (
                format!("{n} links are drawn on other ports than their cables"),
                format!("Settle the ports of {n} links"),
            ),
        };
        let detail = format!(
            "The cable from {} to {} has moved, and the diagram still names the old ports. \"Settle all\" in the list puts that right.",
            port(&run.a),
            port(&run.b)
        );
        let s = list.add(Warn, Cabling, OTHER_PORTS.into(), title, detail, to_do);
        s.count = count;
        s.objects = comparison.moved.iter().flat_map(|(_, run)| run.cables.clone()).collect();
    }
    if let Some(run) = comparison.not_drawn.first() {
        let title = format!("{} missing from the diagram", plural(comparison.not_drawn.len(), "cable run"));
        let detail = format!(
            "{} is cabled to {} and the diagram does not show it.",
            fleet.name(&run.a.device_id),
            fleet.name(&run.b.device_id)
        );
        // With nothing drawn at all there is no diagram to be wrong.
        if !fleet.document.links.is_empty() {
            let to_do = match comparison.not_drawn.len() {
                1 => format!(
                    "Draw the link from {} to {}",
                    short(fleet.name(&run.a.device_id)),
                    short(fleet.name(&run.b.device_id))
                ),
                n => format!("Draw {n} cable runs on the diagram"),
            };
            let s = list.add(Info, Cabling, "runs-not-drawn".into(), title, detail, to_do);
            s.count = comparison.not_drawn.len();
            s.objects = comparison.not_drawn.iter().flat_map(|c| c.cables.clone()).collect();
        }
    }
    if comparison.loose_cables > 0 {
        let count = comparison.loose_cables;
        let title = format!(
            "{} nowhere",
            if count == 1 { "1 cable goes".into() } else { format!("{count} cables go") }
        );
        let detail =
            "They are part of no complete run. Often the panel port is not wired through to its rear.".into();
        list.add(
            Info,
            Cabling,
            LOOSE.into(),
            title,
            detail,
            format!("Connect both ends of {}", cables(count)),
        )
        .count = count;
    }
}

/// Cables that need something in between, one suggestion for each kind of pair, then the ones
/// left as they are, too long, or between ports that do not speak to each other.
fn noted(list: &mut List, fleet: &Fleet, notes: &[&Finding]) {
    let mut cases: Vec<(Case, Vec<Id>, &Finding)> = Vec::new();
    for finding in notes.iter().filter(|f| f.code == BETWEEN) {
        for id in &finding.objects {
            let cable = fleet.document.rack_cables.get(id.as_str());
            let Some(between) = cable.and_then(|c| unsettled(fleet.document, c)) else { continue };
            match cases.iter_mut().find(|(case, ..)| *case == between.case) {
                Some((_, cables, _)) => cables.push(id.clone()),
                None => cases.push((between.case, vec![id.clone()], finding)),
            }
        }
    }
    for (case, wanting, first) in cases {
        let need = if wanting.len() == 1 { "needs" } else { "need" };
        let what = match case {
            Case::CageJack => "a copper module",
            Case::JackFibre => "a media converter",
            Case::FibreModes => "a mode converter",
            Case::WideCage => "a breakout cable",
            Case::FanOut => "a fan-out cord",
            _ => "other plugs",
        };
        let title = format!("{} {need} {what}", plural(wanting.len(), "cable"));
        let id = format!("cable-between-{}", case.key());
        let s = list.add(
            Severity::Info,
            Topic::Cabling,
            id,
            title,
            first.message.clone(),
            format!("Give {} {what}", cables(wanting.len())),
        );
        s.count = wanting.len();
        (s.fix, s.objects) = (Some(Fix::PutBetween { case, cables: wanting.clone() }), wanting);
    }
    for finding in notes.iter().filter(|f| [checks::POWER_OPEN, checks::POWER_SHORT].contains(&f.code)) {
        cable_power(list, fleet, finding, Severity::Info);
    }
    for (code, key, one, many, to_do) in [
        (
            TOO_LONG,
            "cable-reach",
            "1 cable is too long for its kind",
            "cables are too long for their kind",
            "Choose a kind that reaches far enough for",
        ),
        (
            CAUTION,
            "cable-caution",
            "1 cable joins ports that do not speak",
            "cables join ports that do not speak",
            "Check the ports at both ends of",
        ),
        (
            AS_IS,
            "cable-as-is",
            "1 cable is connected as it is",
            "cables are connected as they are",
            "Decide what goes in between for",
        ),
    ] {
        let found: Vec<&&Finding> = notes.iter().filter(|f| f.code == code).collect();
        let Some(first) = found.first() else { continue };
        let title = if found.len() == 1 { one.to_owned() } else { format!("{} {many}", found.len()) };
        let s = list.add(
            Severity::Info,
            Topic::Cabling,
            key.into(),
            title,
            first.message.clone(),
            format!("{to_do} {}", cables(found.len())),
        );
        (s.count, s.objects) = (found.len(), found.iter().flat_map(|f| f.objects.clone()).collect());
    }
}

/// What hangs on one switch and may get no power from it, with what a person can say to that.
fn cable_power(list: &mut List, fleet: &Fleet, finding: &Finding, severity: Severity) {
    // The last of them is the switch.
    let Some((on, things)) = finding.objects.split_last() else { return };
    let (count, is_none) = (things.len(), finding.code == checks::NO_POWER);
    let get = if count == 1 { "gets" } else { "get" };
    let (title, to_do) = match is_none {
        true => (
            format!("{} {get} no power over the network cable", plural(count, "device")),
            format!("Give power to {} on {}", plural(count, "device"), short(fleet.name(on))),
        ),
        false => (
            format!("{} may get no power over the network cable", plural(count, "device")),
            format!(
                "Find out whether {} {get} power from {}",
                plural(count, "device"),
                short(fleet.name(on))
            ),
        ),
    };
    let id = format!("cable-power-{on}");
    let s = list.add(severity, Topic::Cabling, id, title, finding.message.clone(), to_do);
    s.count = count;
    s.objects = finding.objects.clone();
    let is_open = finding.code == checks::POWER_OPEN && crate::poe::is_open(fleet.document, on);
    s.fix = is_open.then(|| Fix::GivesPower(on.clone()));
    s.ways = vec![Fix::OwnSupply(things.to_vec())];
}

fn in_focus(list: &mut List, fleet: &Fleet, reports: &[RackReport], focus: Focus) {
    if let Some(device) = focus.device.and_then(|d| fleet.document.devices.get(d)) {
        let blank = |text: &Option<String>| text.as_deref().is_none_or(|t| t.trim().is_empty());
        let about =
            |s: &mut Suggestion| (s.rack, s.objects) = (device.rack_id.clone(), vec![device.id.clone()]);
        if blank(&device.asset_tag) {
            let detail = format!("{} has no asset tag to hand over with.", device.name);
            about(list.add(
                Severity::Warn,
                Topic::Inventory,
                format!("asset-{}", device.id),
                "No asset tag".into(),
                detail,
                format!("Give {} an asset tag", short(&device.name)),
            ));
        }
        if blank(&device.vendor) && blank(&device.model) {
            let detail = "Add a maker and model so it can be ordered and replaced.".into();
            about(list.add(
                Severity::Info,
                Topic::Inventory,
                format!("model-{}", device.id),
                "No model set".into(),
                detail,
                format!("Give {} a maker and model", short(&device.name)),
            ));
        }
        let rack = device.rack_id.as_ref().and_then(|r| fleet.document.racks.get(r.as_str()));
        if let Some(rack) = rack.filter(|_| device.ru.is_some()) {
            let space = Space::new(rack, fleet.gear_in(rack.id.as_str()).iter().copied());
            let slot = Slot::of(device);
            if let Err(blocked) = space.fit(&slot, Some(&device.id)) {
                let title = format!("{} does not fit where it is", device.name);
                let s = list.add(
                    Severity::Error,
                    Topic::Capacity,
                    format!("fit-{}", device.id),
                    title,
                    blocked.to_string(),
                    format!("Move {} to where it fits", short(&device.name)),
                );
                about(s);
                let free = space.nearest_free(&slot, slot.ru, Some(&device.id));
                s.fix = free.map(|ru| Fix::Move { device: device.id.clone(), ru });
            }
        }
    } else if let Some(report) = reports.iter().find(|r| Some(r.rack.as_str()) == focus.rack) {
        let budget = &report.budget;
        if budget.free() > 0 {
            let name = rack_name(fleet, &report.rack);
            let title = format!("{}U free in {name}", budget.free());
            let detail = format!("It is {} full.", percent(budget.fullness(), 1.));
            list.add(
                Severity::Good,
                Topic::Capacity,
                format!("free-{}", report.rack),
                title,
                detail,
                String::new(),
            )
            .rack = Some(report.rack.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use nexmap_model::{Device, DevicePart, DeviceType::*, PartKind, Rack, RackAccessory};

    use super::*;
    use crate::{analysis::analyse, testing::*};

    fn suggestions(doc: &Document) -> Vec<Suggestion> {
        analyse(doc, Focus::default()).suggestions
    }
    fn find(doc: &Document, id: &str) -> Option<Suggestion> {
        suggestions(doc).into_iter().find(|s| s.id == id)
    }
    fn server(id: &str, ru: i32, watts: f64, feed: PowerFeed) -> Device {
        Device { watts: Some(watts), power_feed: Some(feed), ..with_ports(racked(id, Server, ru, 1), 1) }
    }
    fn rated(id: &str, feed: PowerFeed) -> Device {
        Device { rated_amps: Some(10.), rated_volts: Some(200.), ..strip(id, feed, 8, 24) }
    }
    fn doc(gear: Vec<Device>) -> Document {
        document([rack("r1", 24)], gear, [])
    }

    #[test]
    fn every_suggestion_says_what_to_do_in_few_words() {
        let to_do = |d: &Document, id: &str| find(d, id).unwrap().to_do;
        let mut d = doc(vec![strip("pa", PowerFeed::A, 2, 6), server("s", 9, 100., PowerFeed::Both)]);
        assert_eq!(to_do(&d, "pdu-missing-r1-B"), "Add a PDU on feed B to r1");
        let both = [server("s", 9, 100., PowerFeed::A), server("t", 5, 100., PowerFeed::A)];
        d = doc(both.into_iter().chain([strip("pa", PowerFeed::A, 2, 6)]).collect());
        assert_eq!(to_do(&d, "single-corded"), "Give s and t a second power feed");
        let long = "a name that somebody pasted from a list of parts and never cut".to_owned();
        assert!(short(&long).chars().count() <= 32);
        assert_eq!(names(&[long.clone(), long.clone(), long], "devices"), "3 devices");
        // Whatever else there is to say about these, and it is the most there can be.
        for d in [d, doc(vec![rated("pa", PowerFeed::A), server("s", 9, 2500., PowerFeed::Both)])] {
            for s in suggestions(&d) {
                let first = s.to_do.chars().next();
                assert_eq!(first.is_some_and(char::is_uppercase), s.is_to_do(), "{}: {}", s.id, s.to_do);
                assert!(s.to_do.chars().count() <= 90 && !s.to_do.ends_with('.'), "{}", s.to_do);
            }
        }
    }

    #[test]
    fn a_suggestion_with_nothing_to_go_by_is_not_settled() {
        let settled = |d: &Document, id: &str| is_settled(d, &analyse(d, Focus::default()).racks, id);
        let with = doc(vec![strip("pa", PowerFeed::A, 2, 6), server("s", 9, 100., PowerFeed::Both)]);
        assert!(settled(&with, "pdu-missing-r1-B"));
        // Taking the last strip out does not put a second one in.
        let without = doc(vec![server("s", 9, 100., PowerFeed::Both)]);
        assert!(!settled(&without, "pdu-missing-r1-B"));
        assert!(!settled(&without, "runs-not-drawn"));
        assert!(settled(&without, "single-corded"));
        assert!(settled(&doc(vec![rated("pa", PowerFeed::A)]), "trip-over-pa"));
        assert!(!settled(&doc(vec![strip("pa", PowerFeed::A, 2, 6)]), "trip-over-pa"));
    }

    #[test]
    fn the_most_pressing_suggestion_comes_first() {
        let capped = Rack { max_watts: Some(100.), ..rack("r1", 24) };
        let doc = document([capped], [server("s", 1, 600., PowerFeed::A)], []);
        let analysis = analyse(&doc, Focus { rack: Some("r1"), device: Some("s") });
        assert_eq!(analysis.suggestions[0].title, "r1 is over its power cap");
        assert_eq!(analysis.suggestions[0].detail, "It holds 0.60 kW and its cap is 0.10 kW.");
        assert!(analysis.suggestions.is_sorted_by_key(|s| s.severity));
        assert!(analysis.suggestions.iter().any(|s| s.id == "asset-s"));
        assert_eq!(suggestions(&Document::new("empty"))[0].id, "clean");
    }

    #[test]
    fn gear_that_is_left_out_of_a_full_transfer_switch_is_told_so() {
        let outlets = |n: usize| (1..=n).map(|i| nexmap_model::Interface::new(format!("C13-{i}"))).collect();
        let ats = Device {
            look: Some("transfer".into()),
            interfaces: outlets(2),
            device_type: nexmap_model::DeviceType::Ups,
            power_feed: None,
            ..server("ats", 1, 0., PowerFeed::A)
        };
        let gear = |n: i32| (0..n).map(|i| server(&format!("s{i}"), 9 + i, 100., PowerFeed::A));
        let strips = || [strip("pa", PowerFeed::A, 8, 30), strip("pb", PowerFeed::B, 8, 30)];
        let with = |n| doc(gear(n).chain([ats.clone()]).chain(strips()).collect());
        assert!(find(&with(2), "switch-full-r1").is_none());
        let d = with(3);
        let s = find(&d, "switch-full-r1").unwrap();
        assert_eq!(s.title, "1 device has no outlet in ats");
        assert!(find(&d, "single-corded").is_none());
        // With no strip in the rack that is what is missing first, and nobody can say the rest.
        let d = doc(gear(3).chain([ats.clone()]).collect());
        assert!(find(&d, "pdu-none-r1").is_some());
        assert!(find(&d, "switch-full-r1").is_none() && find(&d, "single-corded").is_none());
    }

    #[test]
    fn a_free_outlet_on_the_other_feed_comes_before_a_new_strip() {
        let gear = |feed: PowerFeed| (0..3).map(move |i| server(&format!("s{i}"), 9 + i, 0., feed.clone()));
        let strips = || [strip("pa", PowerFeed::A, 2, 6), strip("pb", PowerFeed::B, 8, 6)];
        let s = find(&doc(gear(PowerFeed::A).chain(strips()).collect()), "pdu-outlets-r1-A").unwrap();
        assert_eq!(
            s.detail,
            "r1: 3 cords on feed A and 2 outlets for them. 1 device has one supply, and it takes a free outlet on feed B without a new strip."
        );
        assert_eq!(s.to_do, "Move 1 device in r1 to feed B");
        // What needs both feeds cannot go over.
        let s = find(&doc(gear(PowerFeed::Both).chain(strips()).collect()), "pdu-outlets-r1-A").unwrap();
        assert_eq!(s.detail, "r1: 3 cords on feed A and 2 outlets for them.");
    }

    #[test]
    fn a_feed_without_a_strip_or_enough_outlets_can_be_given_one() {
        let mut d = doc(vec![strip("pa", PowerFeed::A, 2, 6), server("s", 9, 100., PowerFeed::Both)]);
        let s = find(&d, "pdu-missing-r1-B").unwrap();
        assert_eq!(s.detail, "r1: 1 unit needs a cord on feed B, but none of its PDUs is on it.");
        let fix = s.fix.unwrap();
        assert_eq!(
            (fix.label().as_str(), fix.is_safe(), fix.apply(&mut d, LengthUnit::Feet)),
            ("Add PDU on feed B", false, 1)
        );
        assert!(find(&d, "pdu-missing-r1-B").is_none());

        let gear = (0..3).map(|i| server(&format!("s{i}"), 9 + i, 0., PowerFeed::A));
        let d = doc(gear.chain([strip("pa", PowerFeed::A, 2, 6)]).collect());
        assert_eq!(
            find(&d, "pdu-outlets-r1-A").unwrap().detail,
            "r1: 3 cords on feed A and 2 outlets for them."
        );
        // Without any, the one thing said is that there is none.
        let mut d = doc(vec![server("s", 1, 0., PowerFeed::Both)]);
        let said = |d: &Document| -> Vec<String> {
            suggestions(d).into_iter().map(|s| s.id).filter(|id| id.starts_with("pdu-")).collect()
        };
        assert_eq!(said(&d), ["pdu-none-r1"]);
        assert_eq!(find(&d, "pdu-none-r1").unwrap().fix.unwrap().apply(&mut d, LengthUnit::Feet), 1);
        assert_eq!(said(&d), ["pdu-missing-r1-B"]);
    }

    /// Two servers with both supplies on a feed without a strip are two units, not four.
    #[test]
    fn units_are_counted_and_not_their_cords() {
        let supply = |id: &str| DevicePart {
            id: id.into(),
            feed: Some(PowerFeed::B),
            ..DevicePart::new(PartKind::Supply)
        };
        let twice = |id: &str, ru| Device {
            parts: vec![supply(&format!("{id}1")), supply(&format!("{id}2"))],
            ..server(id, ru, 0., PowerFeed::B)
        };
        let d = doc(vec![twice("s", 9), twice("t", 11), strip("pa", PowerFeed::A, 8, 24)]);
        let missing = find(&d, "pdu-missing-r1-B").unwrap();
        assert_eq!(missing.detail, "r1: 2 units need a cord on feed B, but none of its PDUs is on it.");
        assert_eq!((missing.count, missing.objects.len()), (1, 2));
        // Of outlets there have to be as many as cords.
        let d = doc(vec![twice("s", 9), twice("t", 11), strip("pb", PowerFeed::B, 3, 24)]);
        let short = find(&d, "pdu-outlets-r1-B").unwrap();
        assert_eq!(short.detail, "r1: 4 cords on feed B and 3 outlets for them.");
        assert_eq!(short.objects.len(), 2);
        assert_eq!(find(&d, "single-corded").unwrap().title, "2 devices on one power feed");
    }

    /// "7 devices on one power feed" of one rack stood over "8 devices on one power feed" of all.
    #[test]
    fn what_is_about_several_racks_says_so() {
        let one = |id: &str, rack: &str, ru| Device {
            rack_id: Some(rack.into()),
            ..server(id, ru, 0., PowerFeed::A)
        };
        let strip =
            |id: &str, rack: &str| Device { rack_id: Some(rack.into()), ..strip(id, PowerFeed::A, 8, 24) };
        let gear = vec![
            one("s", "r1", 3),
            one("t", "r1", 5),
            one("u", "r2", 3),
            strip("pa", "r1"),
            strip("pb", "r2"),
        ];
        let d = document([rack("r1", 24), rack("r2", 24)], gear, []);
        assert_eq!(find(&d, "single-corded").unwrap().title, "3 devices in 2 racks on one power feed");
        // Of several racks it names the one it is about.
        let mut d = d;
        d.devices.remove("u");
        assert_eq!(find(&d, "single-corded").unwrap().title, "2 devices in r1 on one power feed");
    }

    #[test]
    fn a_full_rail_leaves_no_room_for_another_strip() {
        let rails = [("a", PowerFeed::A), ("b", PowerFeed::B)].into_iter().flat_map(|(id, feed)| {
            let rear = strip(id, feed, 1, 24);
            let front = Device { id: format!("{id}f").into(), side: None, ..rear.clone() };
            [rear, front]
        });
        assert_eq!(add_strip(&mut doc(rails.collect()), &"r1".into(), Feed::A), None);
    }

    #[test]
    fn strips_are_weighed_against_their_rating_now_and_after_a_failure() {
        let with = |watts: f64, feed| {
            doc(vec![rated("pa", PowerFeed::A), rated("pb", PowerFeed::B), server("s", 3, watts, feed)])
        };
        let trips = find(&with(2400., PowerFeed::Both), "trip-failover-pa").unwrap();
        assert_eq!(trips.title, "pa trips if feed B fails");
        assert_eq!(trips.detail, "r1: 2.40 kW lands on it, against a rating of 2.00 kW (10 A × 200 V).");
        let over = find(&with(2500., PowerFeed::A), "trip-over-pa").unwrap();
        assert_eq!((over.title.as_str(), over.severity), ("pa is over its rating", Severity::Error));
        let high = find(&with(1700., PowerFeed::Both), "trip-80-pa").unwrap();
        assert_eq!(
            (high.title.as_str(), high.severity),
            ("pa runs past 80% if feed B fails", Severity::Info)
        );
        assert_eq!(find(&with(1700., PowerFeed::A), "trip-80-pa").unwrap().title, "pa runs past 80%");
        assert!(suggestions(&with(1500., PowerFeed::Both)).iter().all(|s| !s.id.starts_with("trip-")));
    }

    #[test]
    fn uneven_feeds_are_raised_only_when_a_move_would_help() {
        let gear = || vec![server("x", 1, 100., PowerFeed::A), server("y", 2, 100., PowerFeed::A)];
        let small = server("z", 5, 10., PowerFeed::B);
        let mut d = doc([gear(), vec![small.clone()]].concat());
        let s = find(&d, "power-imbalance").unwrap();
        assert_eq!(s.detail, "Feeds A and B in r1 are 90% apart.");
        assert_eq!(s.fix.unwrap().apply(&mut d, LengthUnit::Feet), 1);
        assert!(find(&d, "power-imbalance").is_none());
        // Every rack is named as long as there are few of them.
        let beside = |more: usize| {
            let mut d = doc([gear(), vec![small.clone()]].concat());
            for n in 0..more {
                let rack = format!("b{n}");
                let moved = |d: Device| Device {
                    id: format!("{}-{n}", d.id).into(),
                    rack_id: Some(rack.as_str().into()),
                    ..d
                };
                d.racks.insert(Rack {
                    id: rack.as_str().into(),
                    name: format!("Row {n}"),
                    ..d.racks.get("r1").unwrap().clone()
                });
                for device in [gear(), vec![small.clone()]].concat() {
                    d.devices.insert(moved(device));
                }
            }
            find(&d, "power-imbalance").unwrap().detail
        };
        assert!(beside(1).ends_with("So is Row 0."), "{}", beside(1));
        assert!(beside(2).ends_with("So are Row 0 and Row 1."), "{}", beside(2));
        assert!(beside(6).ends_with("So are Row 0, Row 1 and 4 others."), "{}", beside(6));
        // One strip, on A: the only other feed is one with nowhere to plug in.
        let d = doc([gear(), vec![strip("pa", PowerFeed::A, 8, 24)]].concat());
        assert!(find(&d, "power-imbalance").is_none());
        assert_eq!(find(&d, "single-corded").unwrap().objects.len(), 2);
    }

    #[test]
    fn depth_that_cannot_be_checked_is_said_out_loud() {
        let deep = Rack { depth_mm: Some(1000.), ..rack("r1", 24) };
        let known = Device { model: Some("PowerEdge R650".into()), ..racked("a", Server, 1, 1) };
        let gear = [known, racked("b", Server, 3, 1), racked("panel", PatchPanel, 5, 1)];
        let mut d = document([deep.clone()], gear, []);
        let s = find(&d, "depth-unchecked-r1").unwrap();
        assert_eq!((s.title.as_str(), s.objects.len()), ("Depth not checked for 2 units", 2));
        assert_eq!(s.detail, "r1: 1 unit is a model with a known depth.");
        assert!(s.fix.as_ref().unwrap().is_safe());
        let all = suggestions(&d);
        assert_eq!(apply_safe_fixes(&mut d, &all, LengthUnit::Feet), 1);
        let s = find(&d, "depth-unchecked-r1").unwrap();
        assert_eq!((s.detail.as_str(), s.fix), ("r1: add a depth to check them against its 1000 mm.", None));
        assert!(
            find(&document([rack("r1", 24)], [racked("b", Server, 3, 1)], []), "depth-unchecked-r1")
                .is_none()
        );
    }

    #[test]
    fn a_cable_to_a_phone_lacks_no_length_and_costs_no_score() {
        let phone = with_ports(device("phone", IpPhone), 1);
        let gear =
            [with_ports(racked("a", Switch, 1, 1), 4), with_ports(racked("b", Switch, 9, 1), 4), phone];
        let loose = |id: &str, a, b| nexmap_model::RackCable { length_ft: None, ..cable(id, a, b) };
        let mut d = document([rack("r1", 24)], gear, [loose("1", ("a", "a-0"), ("phone", "phone-0"))]);
        let cabling = |d: &Document| {
            let analysis = crate::analysis::analyse(d, Focus::default());
            analysis.rack("r1").unwrap().health.parts.last().unwrap().note.clone()
        };
        assert!(find(&d, "missing-lengths").is_none());
        assert_eq!(cabling(&d), "Cabling is clean.");
        d.rack_cables.insert(loose("2", ("a", "a-1"), ("b", "b-1")));
        assert_eq!(find(&d, "missing-lengths").unwrap().count, 1);
        assert_eq!(cabling(&d), "1 cable without a length.");
    }

    #[test]
    fn safe_fixes_leave_no_safe_fix_behind() {
        let cables = (0..3).map(|i| nexmap_model::RackCable {
            length_ft: None,
            ..cable(&i.to_string(), ("a", &format!("a-{i}")), ("b", &format!("b-{i}")))
        });
        let gear = [with_ports(racked("a", Switch, 1, 1), 4), with_ports(racked("b", Switch, 9, 1), 4)];
        let mut d = document([rack("r1", 24)], gear, cables);
        let all = suggestions(&d);
        assert_eq!(apply_safe_fixes(&mut d, &all, LengthUnit::Feet), 3);
        assert!(suggestions(&d).iter().filter_map(|s| s.fix.as_ref()).all(|f| !f.is_safe()));
        assert_eq!(d.devices.get("a").unwrap().power_feed, None, "nothing else is touched");
    }

    #[test]
    fn an_overfull_manager_and_unmanaged_gear_are_pointed_out() {
        let units =
            || vec![with_ports(racked("a", Switch, 10, 1), 48), with_ports(racked("b", Switch, 12, 1), 48)];
        let cables = |n: usize| {
            (0..n).map(|i| cable(&i.to_string(), ("a", &format!("a-{i}")), ("b", &format!("b-{i}"))))
        };
        let manager =
            Device { rack_accessory: Some(RackAccessory::CableManager), ..racked("cm-01", Generic, 11, 1) };
        let d = document([rack("r1", 42)], units().into_iter().chain([manager]), cables(25));
        assert_eq!(
            find(&d, "manager-full-cm-01").unwrap().detail,
            "cm-01 at U11 holds 25 cords and has room for about 24."
        );
        let d = document([rack("r1", 42)], units(), cables(12));
        assert_eq!(
            find(&d, "unmanaged").unwrap().detail,
            "a has 12 cords and no cable manager within 3U. The same goes for 1 more."
        );
    }

    #[test]
    fn the_diagram_and_the_cabling_are_compared_only_once_there_is_a_diagram() {
        let units = || (0..3).map(|i| with_ports(racked(["a", "b", "c"][i], Switch, 1 + i as i32, 1), 2));
        let mut d = document([rack("r1", 42)], units(), [cable("1", ("a", "a-0"), ("b", "b-0"))]);
        assert!(find(&d, "runs-not-drawn").is_none());
        d.links.insert(link("l", "a", "c"));
        assert!(find(&d, "links-not-cabled").unwrap().detail.starts_with("a to c: the diagram joins them"));
        assert_eq!(find(&d, "runs-not-drawn").unwrap().title, "1 cable run missing from the diagram");
    }

    #[test]
    fn gear_that_overlaps_can_be_moved_to_the_nearest_free_place() {
        let mut d = doc(vec![racked("a", Server, 5, 2), racked("b", Server, 6, 1)]);
        let focus = Focus { rack: None, device: Some("b") };
        let s = analyse(&d, focus).suggestions.into_iter().find(|s| s.id == "fit-b").unwrap();
        assert_eq!(s.detail, "a is in U5–U6 on the front.");
        assert_eq!(s.fix.unwrap().apply(&mut d, LengthUnit::Feet), 1);
        assert_eq!(d.devices.get("b").unwrap().ru, Some(7));
        assert!(analyse(&d, focus).suggestions.iter().all(|s| s.id != "fit-b"));
    }

    #[test]
    fn a_wall_rack_that_is_too_heavy_too_deep_or_shut_behind_is_mentioned() {
        use nexmap_model::{Face, PostType};
        let said = |posts: PostType, cap: Option<f64>, depth: f64, rear: bool| {
            let rack =
                Rack { post_type: Some(posts), max_weight_kg: cap, depth_mm: Some(400.), ..rack("r1", 12) };
            let gear = Device {
                weight_kg: Some(25.),
                depth_mm: Some(depth),
                side: rear.then_some(Face::Rear),
                ..racked("s", Switch, 3, 1)
            };
            let found = analyse(&document([rack], [gear], []), Focus::default()).suggestions;
            let ours = found.into_iter().filter(|s| {
                ["weight-cap", "wall-weight", "wall-rear", "depth-r1"].iter().any(|w| s.id.starts_with(w))
            });
            ours.map(|s| (s.id, s.severity)).collect::<Vec<_>>()
        };
        use Severity::*;
        let is = |found: Vec<(String, Severity)>, wanted: &[(&str, Severity)]| {
            let found: Vec<_> = found.iter().map(|(id, s)| (id.as_str(), *s)).collect();
            assert_eq!(found, wanted);
        };
        is(said(PostType::Wall, Some(40.), 300., false), &[]);
        is(said(PostType::Wall, Some(20.), 300., false), &[("weight-cap-r1", Error)]);
        is(said(PostType::Wall, None, 300., false), &[("wall-weight-r1", Info)]);
        is(said(PostType::Wall, Some(40.), 450., false), &[("depth-r1", Warn)]);
        is(said(PostType::Wall, Some(40.), 300., true), &[("wall-rear-r1", Warn)]);
        // One that swings out shows its rear, and the floor holds anything.
        is(said(PostType::WallSwing, Some(40.), 300., true), &[]);
        is(said(PostType::FourPost, None, 300., true), &[]);
    }
}
