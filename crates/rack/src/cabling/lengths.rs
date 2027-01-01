//! How long a cable has to be, from where its two ports are.

use std::{
    cell::{OnceCell, RefCell},
    collections::HashSet,
};

use nexmap_engine::LengthUnit;
use nexmap_model::{Document, Id, Point, PortRef};

use super::{End, Way, Ways};
use crate::{
    Fleet,
    gear::{Side, Width},
    layout::{CHANNEL_MM, Row, UNIT_MM, cabinet_size, device_rect, drawn_depth, frame_height},
    placement::{Fixing, Slot},
    solid::built_depth,
};

const FOOT_MM: f64 = 304.8;
/// For the bends at the plugs and a little to pull on, both ends together.
const SLACK_MM: f64 = 300.;
/// From the top of the highest rack to the cables in the tray over it.
const TRAY_MM: f64 = 230.;
/// More than this comes from a broken file.
const MOST_FT: f64 = 1000.;

/// What NexMap before 0.8 took for the way from one rack to the next.
const ROW_STEP_FT: f64 = 2.5;

/// Lengths patch cables are sold in, in feet or in metres.
pub fn stock_lengths(unit: LengthUnit) -> [f64; 10] {
    match unit {
        LengthUnit::Feet => [1., 2., 3., 5., 7., 10., 15., 25., 35., 50.],
        LengthUnit::Metres => [0.5, 1., 1.5, 2., 3., 5., 7.5, 10., 15., 20.],
    }
}

/// The shortest cable on sale that is at least this many feet. In feet, as files have it, and a
/// round number in `unit`. Past the longest of the list they go on in steps of 25 ft or 10 m.
pub fn stock_length(feet: f64, unit: LengthUnit) -> f64 {
    let stock = stock_lengths(unit).map(|length| unit.to_feet(length));
    let step = match unit {
        LengthUnit::Feet => 25.,
        LengthUnit::Metres => 10.,
    };
    let longer = || unit.to_feet((unit.of_feet(feet.min(MOST_FT)) / step).ceil() * step);
    stock.into_iter().find(|s| feet <= *s).unwrap_or_else(longer)
}

/// NexMap before 0.8 had none longer than the longest of the list.
fn stock_length_before(feet: f64, unit: LengthUnit) -> f64 {
    stock_length(feet, unit).min(unit.to_feet(stock_lengths(unit)[9]))
}

/// Estimates cable lengths from where the ports are. Every length that nobody has typed comes
/// from here.
pub struct Lengths<'a> {
    fleet: &'a Fleet<'a>,
    unit: LengthUnit,
    /// Made for the first cable that asks.
    ways: RefCell<Option<Ways<'a, 'a>>>,
    row: OnceCell<Row>,
}

/// One end of a run. The places are in its cabinet, as seen from the side it is on.
struct Spot {
    rack: usize,
    side: Side,
    at: Point,
    /// The height it leaves the gear at.
    leaves: f64,
    /// Whether it goes to the left channel.
    left: bool,
    /// From a port at the back of front gear to the back of the rack, where cables run.
    behind: f64,
}

impl Spot {
    fn new(end: &End, other: Option<&End>, depth: f64) -> Self {
        // On tall gear a cable turns a hand's width under its port.
        let leaves = if end.level.is_some() { end.leaves() } else { end.leaves().min(end.port.y + UNIT_MM) };
        let behind = match end.slot.fixing == Fixing::Rack && end.side != end.slot.side {
            true => (depth - drawn_depth(end.device, &end.slot, depth)).max(0.),
            false => 0.,
        };
        Self { rack: end.rack, side: end.side, at: end.port, leaves, left: end.goes_left(other), behind }
    }
}

impl<'a> Lengths<'a> {
    pub fn new(fleet: &'a Fleet<'a>, unit: LengthUnit) -> Self {
        Self { fleet, unit, ways: RefCell::new(None), row: OnceCell::new() }
    }

    /// Feet of cable between two ports, rounded up to a length on sale. `None` unless both are
    /// racked, and in one area: nobody can tell from the row how far one room is from another.
    pub fn between(&self, a: &PortRef, b: &PortRef) -> Option<f64> {
        Some(stock_length(self.needed(a, b)?, self.unit))
    }

    /// The same for two devices, before anybody has chosen the ports: from the middle of each.
    pub fn between_gear(&self, a: &Id, b: &Id) -> Option<f64> {
        self.places(a, b)?;
        Some(stock_length(self.round(&self.middle(a)?, &self.middle(b)?), self.unit))
    }

    /// Whether a length is what would be estimated, in one unit or the other, or what NexMap
    /// before 0.8 made of the same two ends.
    pub(crate) fn is_estimate(&self, feet: f64, a: &PortRef, b: &PortRef) -> bool {
        let is = |needed: Option<f64>, stock: fn(f64, LengthUnit) -> f64| {
            needed.is_some_and(|n| LengthUnit::ALL.iter().any(|unit| stock(n, *unit) == feet))
        };
        is(self.needed(a, b), stock_length)
            || is(self.needed_before(&a.device_id, &b.device_id), stock_length_before)
    }

    /// The same, however the racks of that room stood when it was estimated: a length stays as it
    /// is when they are put in another order.
    pub(crate) fn may_be_estimate(&self, feet: f64, a: &PortRef, b: &PortRef) -> bool {
        if self.is_estimate(feet, a, b) {
            return true;
        }
        let Some([from, to]) = self.places(&a.device_id, &b.device_id) else { return false };
        let own = |area: usize| self.fleet.areas()[area].racks.clone();
        let Some(racks) = self.fleet.area_at(from).map(own).filter(|_| from != to) else { return false };
        let (Some(now), Some(before)) = (self.needed(a, b), self.needed_before(&a.device_id, &b.device_id))
        else {
            return false;
        };
        let row = self.row.get_or_init(|| Row::new(self.fleet));
        let x = |rack: usize| row.cabinets[rack].rect.x;
        let least = now - (x(from) - x(to)).abs() / FOOT_MM;
        let most = least + (x(racks.end - 1) - x(racks.start)) / FOOT_MM;
        LengthUnit::ALL.iter().any(|&unit| {
            let on_sale = stock_length(feet, unit) == feet;
            let old = |apart: usize| {
                let feet = before + (apart as f64 - from.abs_diff(to) as f64) * ROW_STEP_FT;
                stock_length_before(feet, unit)
            };
            on_sale && (stock_length(least, unit)..=stock_length(most, unit)).contains(&feet)
                || (1..racks.len()).any(|apart| old(apart) == feet)
        })
    }

    /// Where the racks of two devices are in the row, when a length can be told at all.
    fn places(&self, a: &Id, b: &Id) -> Option<[usize; 2]> {
        let place = |id: &Id| {
            let device = self.fleet.device(id)?;
            device.ru?;
            self.fleet.place_of(device.rack_id.as_ref()?.as_str())
        };
        let (a, b) = (place(a)?, place(b)?);
        (self.fleet.area_at(a) == self.fleet.area_at(b)).then_some([a, b])
    }

    fn needed(&self, a: &PortRef, b: &PortRef) -> Option<f64> {
        self.places(&a.device_id, &b.device_id)?;
        let mut ways = self.ways.borrow_mut();
        let ways = ways.get_or_insert_with(|| Ways::new(self.fleet));
        let [from, to] = [a, b].map(|at| ways.end(at));
        let (Some(from), Some(to)) = (&from, &to) else {
            // A port that no face shows is somewhere on its gear.
            let spot = |end: &Option<End>, at: &PortRef| match end {
                Some(end) => Some(Spot::new(end, None, self.depth(end.rack))),
                None => self.middle(&at.device_id),
            };
            return Some(self.round(&spot(&from, a)?, &spot(&to, b)?));
        };
        let shared = from.rack == to.rack && from.side == to.side;
        let a = Spot::new(from, shared.then_some(to), self.depth(from.rack));
        let b = Spot::new(to, shared.then_some(from), self.depth(to.rack));
        let across = (a.at.x - b.at.x).abs();
        let run = match Way::between(from, to) {
            Way::Straight => across + (a.at.y - b.at.y).abs(),
            Way::Level => {
                let in_a = from.level.is_some() || to.level.is_none() && !from.on_rail();
                let y = if in_a { a.leaves } else { b.leaves };
                across + (a.at.y - y).abs() + (b.at.y - y).abs()
            }
            Way::Round => return Some(self.round(&a, &b)),
        };
        Some((run + a.behind + b.behind + SLACK_MM) / FOOT_MM)
    }

    fn depth(&self, rack: usize) -> f64 {
        let rack = self.fleet.racks()[rack];
        built_depth(rack, self.fleet.gear_in(rack.id.as_str())).into()
    }

    /// The feet of a cable that goes to a side channel, along it, and back or overhead.
    fn round(&self, a: &Spot, b: &Spot) -> f64 {
        let racks = self.fleet.racks();
        let channel = |s: &Spot, left: bool| match left {
            true => CHANNEL_MM / 2.,
            false => cabinet_size(racks[s.rack]).0 - CHANNEL_MM / 2.,
        };
        let to_channel =
            |s: &Spot, left: bool| (s.at.y - s.leaves).abs() + (s.at.x - channel(s, left)).abs() + s.behind;
        let along = if a.rack != b.rack {
            // Over the highest rack of the row, as it is drawn.
            let row = self.row.get_or_init(|| Row::new(self.fleet));
            let up = |s: &Spot| row.cabinets[s.rack].rect.y + s.leaves + TRAY_MM;
            let across =
                |s: &Spot| row.cabinets[s.rack].rect.x + channel(s, s.left == (s.side == Side::Front));
            // From front to rear it crosses above the others.
            let rear = if a.side == Side::Rear { a.rack } else { b.rack };
            let through = if a.side == b.side { 0. } else { self.depth(rear) + 3. * UNIT_MM };
            up(a) + up(b) + (across(a) - across(b)).abs() + through
        } else if a.side == b.side {
            (a.leaves - b.leaves).abs()
        } else {
            // Under the lowest unit or over the highest one to the other side.
            let both = a.leaves + b.leaves;
            both.min(2. * frame_height(racks[a.rack]) - both) + self.depth(a.rack)
        };
        // On the other side of the rack the same channel is on the other hand.
        let left = match a.rack == b.rack {
            true => a.left == (a.side == b.side),
            false => b.left,
        };
        (to_channel(a, a.left) + along + to_channel(b, left) + SLACK_MM) / FOOT_MM
    }

    /// The middle of a unit, for gear without the port in question.
    fn middle(&self, id: &Id) -> Option<Spot> {
        let device = self.fleet.device(id)?;
        let rack = self.fleet.place_of(device.rack_id.as_ref()?.as_str())?;
        let (rect, slot) = (device_rect(self.fleet.racks()[rack], device), Slot::of(device));
        let at = Point { x: rect.x + rect.width / 2., y: rect.y + rect.height / 2. };
        let left = slot.channel() == Width::Left;
        Some(Spot { rack, side: slot.side, at, leaves: at.y, left, behind: 0. })
    }

    /// How NexMap reckoned before 0.8: from the lowest unit of each device, whatever port it was.
    /// Projects hold such lengths, and they are still known as estimates.
    fn needed_before(&self, a: &Id, b: &Id) -> Option<f64> {
        let [rack_a, rack_b] = self.places(a, b)?;
        let ru = |id: &Id| self.fleet.device(id)?.ru;
        let height = (i64::from(ru(a)?) - i64::from(ru(b)?)).unsigned_abs() as f64 * 1.75 / 12.;
        let slack = if rack_a == rack_b { 3. } else { 6. };
        Some(height + rack_a.abs_diff(rack_b) as f64 * ROW_STEP_FT + slack)
    }
}

/// Fills in the length of every cable that has none and can be estimated.
/// Lengths already recorded are kept. Returns how many were filled.
pub fn fill_lengths(document: &mut Document, unit: LengthUnit) -> usize {
    let fleet = Fleet::new(document);
    let lengths = Lengths::new(&fleet, unit);
    let missing = document.rack_cables.iter().filter(|c| c.length_ft.is_none());
    let found: Vec<(Id, f64)> =
        missing.filter_map(|c| Some((c.id.clone(), lengths.between(&c.a_end, &c.b_end)?))).collect();
    for (id, feet) in &found {
        document.rack_cables.update(id.as_str(), |c| c.estimate(Some(*feet)));
    }
    found.len()
}

/// What NexMap would say of the length of a cable, beside what is there.
#[derive(Clone, Debug, PartialEq)]
pub struct Estimate {
    pub cable: Id,
    pub now: Option<f64>,
    /// `None` where nobody can tell, such as between two rooms.
    pub new: Option<f64>,
    /// Whether somebody typed the one that is there. `None` if it is from before NexMap noted that.
    pub typed: Option<bool>,
}

impl Estimate {
    /// Whether the length would change. One that is right stays as it is, typed or not.
    pub fn changes(&self) -> bool {
        self.new.is_some_and(|new| self.now.is_none_or(|now| (now - new).abs() > 1e-6))
    }
}

pub fn estimates(document: &Document, cables: &[Id], unit: LengthUnit) -> Vec<Estimate> {
    let fleet = Fleet::new(document);
    let lengths = Lengths::new(&fleet, unit);
    let cables = cables.iter().filter_map(|id| document.rack_cables.get(id.as_str()));
    cables
        .map(|c| Estimate {
            cable: c.id.clone(),
            now: c.length_ft,
            new: lengths.between(&c.a_end, &c.b_end),
            typed: match (c.length_ft, c.is_estimated()) {
                (None, _) => Some(false),
                (_, Some(estimated)) => Some(!estimated),
                (Some(feet), None) if lengths.may_be_estimate(feet, &c.a_end, &c.b_end) => Some(false),
                _ => None,
            },
        })
        .collect()
}

/// Estimates these lengths anew, whoever they are from. Returns how many have changed.
pub fn estimate_anew(document: &mut Document, cables: &[Id], unit: LengthUnit) -> usize {
    let mut found = estimates(document, cables, unit);
    found.retain(Estimate::changes);
    for own in &found {
        document.rack_cables.update(own.cable.as_str(), |c| c.estimate(own.new));
    }
    found.len()
}

/// What became of the lengths of cables whose ports are drawn in another place now.
/// Each is named by its two ends.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Anew {
    /// They were estimated, and are now estimated from the new place.
    pub anew: Vec<String>,
    /// Somebody typed them, so they stay, although the way is another one.
    pub typed: Vec<String>,
}

impl Anew {
    /// What is said about it, if anything.
    pub fn words(&self) -> Option<String> {
        let which = |ends: &[String]| match ends {
            [a, b, _, _, ..] => format!("{a}; {b}; and {} more", ends.len() - 2),
            _ => ends.join("; "),
        };
        let anew = match self.anew.len() {
            0 => None,
            1 => Some("1 cable now ends in another place, so its length is estimated anew".to_owned()),
            n => Some(format!("{n} cables now end in another place, so their lengths are estimated anew")),
        };
        let typed = match self.typed.len() {
            0 => None,
            1 => Some("1 length you typed stays. Look at it".to_owned()),
            n => Some(format!("{n} lengths you typed stay. Look at them")),
        };
        let anew = anew.map(|words| format!("{words}: {}.", which(&self.anew)));
        let typed = typed.map(|words| format!("{words}: {}.", which(&self.typed)));
        let all: Vec<String> = anew.into_iter().chain(typed).collect();
        (!all.is_empty()).then(|| all.join(" "))
    }
}

/// Once the ports of these devices are in another order: a length that was estimated is estimated
/// anew, in the unit it was in. One that somebody typed stays, as when a rack moves.
pub fn measure_anew(before: &Document, after: &mut Document, devices: &HashSet<Id>) -> Anew {
    let (was, now) = (Fleet::new(before), Fleet::new(after));
    let (then, lengths) =
        (Lengths::new(&was, LengthUnit::default()), Lengths::new(&now, LengthUnit::default()));
    let mut found = Anew::default();
    let mut new = Vec::new();
    let name = |end: &PortRef| {
        let port = now.device(&end.device_id).and_then(|d| d.interface(end.iface_id.as_str()));
        format!("{} {}", now.name(&end.device_id), port.map_or("", |p| p.name.as_str()))
    };
    for cable in after.rack_cables.iter() {
        let (a, b) = (&cable.a_end, &cable.b_end);
        if !devices.contains(&a.device_id) && !devices.contains(&b.device_id) {
            continue;
        }
        let old = before.rack_cables.get(cable.id.as_str()).filter(|old| old.length_ft == cable.length_ft);
        let Some((old, feet)) = old.and_then(|old| Some((old, old.length_ft?))) else { continue };
        let (Some(from), Some(to)) = (then.needed(&old.a_end, &old.b_end), lengths.needed(a, b)) else {
            continue;
        };
        if from == to {
            continue;
        }
        if old.is_estimated().unwrap_or_else(|| then.may_be_estimate(feet, &old.a_end, &old.b_end)) {
            let unit = LengthUnit::ALL.into_iter().find(|unit| stock_length(feet, *unit) == feet);
            let length = stock_length(to, unit.unwrap_or_default());
            if feet != length {
                found.anew.push(format!("{} to {}", name(a), name(b)));
            }
            new.push((cable.id.clone(), length));
        } else {
            found.typed.push(format!("{} to {}", name(a), name(b)));
        }
    }
    for (id, length) in new {
        after.rack_cables.update(id.as_str(), |c| c.estimate(Some(length)));
    }
    found
}

#[cfg(test)]
mod tests {
    use LengthUnit::{Feet, Metres};
    use nexmap_model::{Bay, Device, DeviceType, Face, PowerFeed, RackCable};

    use super::*;
    use crate::{
        cabling::{Plug, connect, move_end},
        catalogue::{GEAR, gear},
        placement::mount_new,
        rooms::ready,
        solid::Room,
        testing::*,
    };

    fn ports(doc: &Document, id: &Id) -> Vec<PortRef> {
        let device = doc.devices.get(id.as_str()).unwrap();
        device.interfaces.iter().map(|p| at(id.as_str(), p.id.as_str())).collect()
    }

    #[test]
    fn a_length_is_the_next_one_on_sale_and_never_too_short() {
        assert_eq!([0.5, 4., 10., 50.].map(|feet| stock_length(feet, Feet)), [1., 5., 10., 50.]);
        assert_eq!([51., 101., f64::MAX].map(|feet| stock_length(feet, Feet)), [75., 125., 1000.]);
        assert_eq!([64., 70.].map(|feet| Metres.of_feet(stock_length(feet, Metres))), [20., 30.]);
    }

    /// A strip as high as the rack counted as being at U1: a cord to the top of it got 3 ft, and
    /// one to the outlet beside a switch at U36 got 10.
    #[test]
    fn a_cord_is_as_long_as_the_way_from_its_inlet_to_its_outlet() {
        let mut doc = document([rack("r1", 42)], [strip("pa", PowerFeed::A, 24, 42)], []);
        let key = gear("server-1u").unwrap();
        let [low, high] = [1, 36].map(|ru| mount_new(&mut doc, key, "r1", &key.slot(ru, 1)).unwrap());
        let inlet = |id: &Id| {
            let device = doc.devices.get(id.as_str()).unwrap();
            let supply = &crate::parts::supplies_of(device)[0];
            at(id.as_str(), device.ports_of(&supply.part.id).next().unwrap().id.as_str())
        };
        let fleet = Fleet::new(&doc);
        let outlet = |i: usize| at("pa", &format!("pa-o{i}"));
        let feet =
            |unit: &Id, i: usize| Lengths::new(&fleet, Feet).between(&inlet(unit), &outlet(i)).unwrap();
        assert_eq!((feet(&low, 1), feet(&low, 24)), (10., 2.));
        assert_eq!((feet(&high, 4), feet(&high, 24)), (2., 7.));
        // From either end it is the same, and the farther outlet never gets the shorter cord.
        let lengths = Lengths::new(&fleet, Feet);
        for i in 1..=24 {
            assert_eq!(lengths.between(&inlet(&low), &outlet(i)), lengths.between(&outlet(i), &inlet(&low)));
            assert!(i == 1 || feet(&low, i) <= feet(&low, i - 1));
        }
    }

    /// What the length of each cable has to spare over the way that is drawn in 3D, in millimetres.
    fn spare(doc: &Document) -> Vec<f64> {
        let fleet = Fleet::new(doc);
        let lengths = Lengths::new(&fleet, Feet);
        let spare = |cord: &crate::solid::Cord| {
            let cable = doc.rack_cables.get(cord.id.as_str()).unwrap();
            let feet = lengths.needed(&cable.a_end, &cable.b_end)?;
            assert!(lengths.between(&cable.a_end, &cable.b_end).unwrap() >= feet);
            Some(feet * FOOT_MM - f64::from(cord.length))
        };
        Room::new(doc, None).cords.iter().filter_map(spare).collect()
    }

    #[test]
    fn a_length_covers_the_cable_as_it_is_drawn() {
        let mut count = 0;
        for ready in ready() {
            let spare = spare(&ready.document(Metres));
            assert!(spare.iter().all(|s| (100. ..400.).contains(s)), "{}: {spare:?}", ready.key());
            count += spare.len();
        }
        assert!(count > 400, "{count}");
        // Any gear anywhere, joined anyhow.
        let mut all = Vec::new();
        for seed in 1..=300 {
            let mut dice = Dice(seed);
            let mut doc = document([rack("r1", 42), rack("r2", 24), rack("r3", 42)], [], []);
            let mut found = Vec::new();
            for _ in 0..14 {
                let gear = &GEAR[dice.below(GEAR.len())];
                let (rack, height) = [("r1", 42), ("r2", 24), ("r3", 42)][dice.below(3)];
                let span = if gear.full_height { height } else { gear.span.min(height) };
                let slot = gear.slot(1 + dice.below((height - span) as usize + 1) as i32, span);
                let Ok(id) = mount_new(&mut doc, gear, rack, &slot) else { continue };
                if dice.one_in(4) {
                    doc.devices.update(id.as_str(), |d| d.side = Some(Face::Rear));
                }
                found.extend(ports(&doc, &id));
            }
            for i in 0..if found.len() > 1 { 30 } else { 0 } {
                let [a, b] = [0, 1].map(|_| found[dice.below(found.len())].clone());
                if a != b {
                    doc.rack_cables
                        .insert(RackCable { id: format!("c{i}").into(), ..RackCable::new(a, b, "#000") });
                }
            }
            all.extend(spare(&doc));
        }
        // A port right in the middle may go to the other side there, and gear that stands back to
        // back is moved a little. No other cable comes near its end.
        all.sort_by(f64::total_cmp);
        let odd = all.iter().filter(|s| !(50. ..500.).contains(*s)).count();
        assert!(all.len() > 4000 && odd * 1000 < all.len(), "{odd} of {}", all.len());
        assert!(all[0] > -400. && all[all.len() - 1] < 800., "{} {}", all[0], all[all.len() - 1]);
    }

    #[test]
    fn only_racked_gear_of_one_area_gets_a_length() {
        let gear = |id: &str, ru| with_ports(racked(id, DeviceType::Switch, ru, 1), 4);
        let wild =
            [gear("x", i32::MIN), gear("y", i32::MAX), with_ports(device("off", DeviceType::Switch), 4)];
        let doc = document([rack("r1", 42)], [vec![gear("a", 10), gear("b", 12)], wild.into()].concat(), []);
        let fleet = Fleet::new(&doc);
        let lengths = Lengths::new(&fleet, Feet);
        let feet = |a: &str, b: &str| lengths.between(&at(a, &format!("{a}-0")), &at(b, &format!("{b}-0")));
        assert_eq!((feet("a", "b"), feet("a", "off")), (Some(2.), None));
        assert_eq!(feet("x", "y"), Some(1000.));
        // Without ports it goes by the middle of the gear, and so where a port is not known.
        let gear = lengths.between_gear(&"a".into(), &"b".into()).unwrap();
        assert_eq!(lengths.between(&at("a", "gone"), &at("b", "gone")), Some(gear));
        assert_eq!(lengths.between_gear(&"a".into(), &"off".into()), None);
    }

    /// Projects from before 0.8 hold lengths that were reckoned from the lowest units.
    #[test]
    fn a_stored_length_stays_and_an_older_estimate_is_still_known_as_one() {
        let bay = |d: Device| Device { bay: Some(Bay::Right), ..d };
        let server = with_ports(racked("s", DeviceType::Server, 36, 1), 2);
        let server = Device { side: Some(Face::Rear), ..server };
        let gear = [server, bay(strip("pa", PowerFeed::A, 24, 42)), strip("pb", PowerFeed::B, 24, 42)];
        let mut doc = document([rack("r1", 42)], gear, []);
        let join = |doc: &mut Document, i: usize| {
            connect(doc, at("s", &format!("s-{i}")), at("pa", &format!("pa-o{}", 4 + i)), "#000", Feet)
                .unwrap()
        };
        let (old, typed) = (join(&mut doc, 0), join(&mut doc, 1));
        // 35 units and 3 ft made 10 ft.
        doc.rack_cables.update(old.as_str(), |c| c.length_ft = Some(10.));
        doc.rack_cables.update(typed.as_str(), |c| c.length_ft = Some(11.));
        assert_eq!(fill_lengths(&mut doc, Feet), 0);
        let length = |doc: &Document, id: &Id| doc.rack_cables.get(id.as_str()).unwrap().length_ft;
        assert_eq!((length(&doc, &old), length(&doc, &typed)), (Some(10.), Some(11.)));
        // It is made anew when an end goes elsewhere, and a typed one is not.
        assert_eq!(move_end(&mut doc, old.as_str(), Plug::B, at("pb", "pb-o4"), Feet), Ok(true));
        assert_eq!(move_end(&mut doc, typed.as_str(), Plug::B, at("pb", "pb-o5"), Feet), Ok(false));
        assert_eq!((length(&doc, &old), length(&doc, &typed)), (Some(2.), Some(11.)));
    }

    #[test]
    fn estimating_anew_says_what_was_typed_and_changes_only_what_is_asked_for() {
        let gear = ["a", "b", "c"].map(|id| with_ports(racked(id, DeviceType::Server, 10, 1), 4));
        let mut doc = document([rack("r1", 42)], gear, []);
        doc.devices.update("c", |d| (d.rack_id, d.ru) = (None, None));
        let mut join = |i: usize, to: &str| {
            connect(&mut doc, at("a", &format!("a-{i}")), at(to, &format!("{to}-{i}")), "#000", Feet).unwrap()
        };
        let ids = [join(0, "b"), join(1, "b"), join(2, "b"), join(3, "c")];
        doc.devices.update("b", |d| d.ru = Some(40));
        doc.rack_cables.update(ids[1].as_str(), |c| c.give_length(Some(16.)));
        // From before NexMap noted who said it.
        doc.rack_cables.update(ids[2].as_str(), |c| {
            c.estimate(None);
            c.length_ft = Some(17.);
        });
        let found = estimates(&doc, &ids, Feet);
        assert_eq!(
            found.iter().map(|e| e.typed).collect::<Vec<_>>(),
            [Some(false), Some(true), None, Some(false)]
        );
        assert_eq!(found.iter().map(Estimate::changes).collect::<Vec<_>>(), [true, true, true, false]);
        let right = found[0].new;
        assert_eq!(estimate_anew(&mut doc, &[ids[0].clone(), ids[3].clone()], Feet), 1);
        let length = |doc: &Document, i: usize| doc.rack_cables.get(ids[i].as_str()).unwrap().length_ft;
        assert_eq!([0, 1, 2, 3].map(|i| length(&doc, i)), [right, Some(16.), Some(17.), None]);
        // Asked for, a typed one goes too, and is an estimate from then on.
        assert_eq!(estimate_anew(&mut doc, &ids, Feet), 2);
        assert_eq!([0, 1, 2].map(|i| length(&doc, i)), [right; 3]);
        assert_eq!(doc.rack_cables.get(ids[1].as_str()).unwrap().is_estimated(), Some(true));
        // One that somebody typed and that is right stays theirs.
        doc.rack_cables.update(ids[0].as_str(), |c| c.give_length(right));
        assert_eq!(estimate_anew(&mut doc, &ids, Feet), 0);
        assert_eq!(doc.rack_cables.get(ids[0].as_str()).unwrap().is_estimated(), Some(false));
    }

    #[test]
    fn a_length_that_somebody_gave_stays_though_it_is_what_nexmap_would_say() {
        let gear = ["a", "b", "c"].map(|id| with_ports(racked(id, DeviceType::Server, 10, 1), 2));
        let mut doc = document([rack("r1", 42)], gear, []);
        doc.devices.update("c", |d| d.ru = Some(30));
        let id = connect(&mut doc, at("a", "a-0"), at("b", "b-0"), "#000", Feet).unwrap();
        let cable = |doc: &Document| doc.rack_cables.get(id.as_str()).unwrap().clone();
        assert_eq!(cable(&doc).is_estimated(), Some(true));
        let mut given = doc.clone();
        given.rack_cables.update(id.as_str(), |c| c.give_length(c.length_ft));
        assert_eq!(cable(&given).is_estimated(), Some(false));
        for (doc, again) in [(&mut doc, true), (&mut given, false)] {
            let before = cable(doc).length_ft;
            assert_eq!(move_end(doc, id.as_str(), Plug::B, at("c", "c-0"), Feet), Ok(again));
            assert_eq!(cable(doc).length_ft != before, again);
        }
        // An older version typed another length over the estimate, and kept the mark.
        doc.rack_cables.update(id.as_str(), |c| c.length_ft = Some(77.));
        assert_eq!(cable(&doc).is_estimated(), None);
        assert_eq!(move_end(&mut doc, id.as_str(), Plug::B, at("c", "c-1"), Feet), Ok(false));
    }
}
