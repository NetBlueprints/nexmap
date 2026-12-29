//! What would keep gear on when a feed fails: a spare supply on the other feed, a strip there
//! for it, or a second supply in a bay that waits for one.
//!
//! A UPS is not among them. In the test of a feed it goes down with its feed, so by the numbers
//! it never keeps anything on, and nothing may be promised that the test does not say. Nor is a
//! second supply for gear that says nothing of one: nobody can know that it takes it.

use std::{cmp::Reverse, collections::HashSet};

use nexmap_engine::{
    LengthUnit,
    fit::{Connector, Flow, connector},
    topology::display_name,
};
use nexmap_model::{Device, Document, Id, PartKind};
use nexmap_rack::{
    Feed,
    gear::{feed_of_source, feeds_of, has_slot, is_pdu, is_rack_ups, is_transfer_switch, needs_power_cord},
    parts::supplies_of,
    power::{RackPower, leads},
};

use crate::{
    Change, Cost, Tried, Trouble,
    sums::{Gain, Powered, Sums, dark, unpowered},
};

/// Units of one rack that are looked at one by one.
const MOST_UNITS: usize = 96;

/// How many supplies a unit is known to have.
fn known_supplies(device: &Device) -> usize {
    match supplies_of(device).len() {
        0 => {
            let inlet = |c: Connector| matches!(c, Connector::Power(p) if p.flow != Some(Flow::Outlet));
            device.interfaces.iter().filter(|p| inlet(connector(device, p))).count()
        }
        n => n,
    }
}

/// Whether anybody can tell how many supplies a unit has.
pub(crate) fn says_its_supplies(device: &Device) -> bool {
    known_supplies(device) > 0
}

pub(crate) fn find(sums: &Sums, stop: &dyn Fn() -> bool, found: &mut Vec<Tried>) -> Option<()> {
    for (i, rack) in sums.racks.iter().enumerate() {
        if stop() {
            return None;
        }
        let woken = wake(sums, i, found);
        if rack.dark.iter().all(HashSet::is_empty) {
            continue;
        }
        in_rack(sums, i, &woken, found);
    }
    Some(())
}

/// A strip for gear that has no power today, because no outlet is left for its cords. Returns
/// the feeds that one was found for. A second one only where it is for other gear.
fn wake(sums: &Sums, at: usize, found: &mut Vec<Tried>) -> Vec<Feed> {
    let rack = &sums.racks[at];
    let none = unpowered(&rack.power);
    if none.is_empty() {
        return Vec::new();
    }
    let mut strips: Vec<(Feed, HashSet<Id>, Gain)> = Vec::new();
    for feed in Feed::BOTH {
        let coverage = rack.power.coverage(feed);
        if coverage.cords <= coverage.outlets {
            continue;
        }
        let change = Change::Strip { rack: rack.rack.clone(), feed, devices: Vec::new() };
        let mut document = sums.document.clone();
        change.apply(&mut document, LengthUnit::default());
        let Some(power) = power_of(&document, &rack.rack) else { continue };
        let (left, dark) = (unpowered(&power), dark(&power));
        // It has to stay on when the other feed fails, or a strip that trips would be no answer.
        let falls = &dark[feed.other() as usize];
        let on: HashSet<Id> =
            none.iter().filter(|id| !left.contains(*id) && !falls.contains(*id)).cloned().collect();
        let gain = sums.change(&sums.feeds_with(at, &dark)).filter(|_| left.is_subset(&none));
        if let Some(gain) = gain.filter(|_| !on.is_empty()) {
            strips.push((feed, on, gain));
        }
    }
    strips.sort_by_key(|(feed, on, gain)| (Reverse(on.len()), Reverse(gain.worth), *feed));
    if strips.len() == 2 && strips[1].1.is_subset(&strips[0].1) {
        strips.pop();
    }
    let name = sums.document.racks.get(rack.rack.as_str()).map_or("the rack", |r| r.name.as_str());
    for (feed, on, gain) in &strips {
        found.push(Tried {
            small: false,
            change: Change::Strip { rack: rack.rack.clone(), feed: *feed, devices: Vec::new() },
            cost: Cost::Strip,
            trouble: Trouble::Feed(feed.other()),
            worth: gain.worth,
            stays_on: gain.stays_on,
            wakes: sums.document.devices.ids().filter(|id| on.contains(*id)).cloned().collect(),
            only: None,
            note: None,
            steps: 1,
            kin: format!("wake {feed}"),
            name: name.to_owned(),
        });
    }
    strips.into_iter().map(|(feed, ..)| feed).collect()
}

/// `woken` are the feeds that have a strip in the list already.
fn in_rack(sums: &Sums, at: usize, woken: &[Feed], found: &mut Vec<Tried>) {
    let rack = &sums.racks[at];
    let fleet_gear: Vec<&Device> = sums
        .document
        .devices
        .iter()
        .filter(|d| d.rack_id.as_ref() == Some(&rack.rack) && needs_power_cord(d))
        .collect();
    let locked = |d: &Device| sums.document.layers.get(d.layer_id.as_str()).is_some_and(|l| l.locked);
    let mut units: Vec<&Device> = fleet_gear
        .into_iter()
        .filter(|d| rack.dark.iter().any(|dark| dark.contains(&d.id)) && !locked(d))
        .collect();
    units.sort_by(|a, b| {
        let heavy = |d: &Device| sums.weigh([&d.id]);
        heavy(b)
            .cmp(&heavy(a))
            .then_with(|| display_name(a).cmp(display_name(b)))
            .then_with(|| a.id.cmp(&b.id))
    });
    units.truncate(MOST_UNITS);
    let name = sums.document.racks.get(rack.rack.as_str()).map_or("the rack", |r| r.name.as_str());
    let gain = |change: &Change| {
        let mut document = sums.document.clone();
        change.apply(&mut document, LengthUnit::default());
        let power = power_of(&document, &rack.rack)?;
        // Gear that lost its power altogether does not go dark any more, and is no better.
        if !unpowered(&power).is_subset(&sums.unpowered) {
            return None;
        }
        sums.gain(&sums.feeds_with(at, &dark(&power)))
    };
    // As many as gain by it together. One that finds no outlet, or is too much for the strip,
    // stays where it is.
    let pick = |change: &dyn Fn(Vec<Id>) -> Change, from: &[Id]| {
        // Mostly it is all of them, and then there is no need to go one by one.
        if from.is_empty() {
            return None;
        }
        let whole = gain(&change(from.to_vec())).map(|gain| (from.to_vec(), gain));
        if whole.as_ref().is_some_and(|(_, gain)| gain.stays_on.1 >= from.len()) {
            return whole;
        }
        let mut best: Option<(Vec<Id>, Gain)> = None;
        for id in from {
            let mut more = best.as_ref().map_or_else(Vec::new, |(chosen, _)| chosen.clone());
            more.push(id.clone());
            let gain = gain(&change(more.clone()));
            if let Some(gain) = gain.filter(|gain| best.as_ref().is_none_or(|(_, best)| *gain > *best)) {
                best = Some((more, gain));
            }
        }
        // Some only gain together, when one leaves the outlet that another needs.
        best.into_iter().chain(whole).max_by_key(|(devices, gain)| (*gain, Reverse(devices.len())))
    };
    let mut keep = |change: Change, cost, gain: Gain, steps, kin: String, name: &str| {
        found.push(Tried {
            small: false,
            change,
            cost,
            // The feed it has to hold through is the one whose failure costs more.
            trouble: Trouble::Feed(gain.feed),
            worth: gain.worth,
            stays_on: gain.stays_on,
            wakes: Vec::new(),
            only: None,
            note: None,
            steps,
            kin,
            name: name.to_owned(),
        });
    };

    // A cord that only has to be plugged in somewhere else.
    let spare = |feed: Feed| -> Vec<Id> {
        let dark = &rack.dark[feed.other() as usize];
        units.iter().filter(|d| known_supplies(d) > 1 && dark.contains(&d.id)).map(|d| d.id.clone()).collect()
    };
    for feed in Feed::BOTH {
        let there = has_feed(sums, at, feed);
        let cords = |devices: Vec<Id>| Change::Cords { rack: rack.rack.clone(), feed, devices };
        let mut waits = spare(feed);
        if there && let Some((chosen, gain)) = pick(&cords, &waits) {
            waits.retain(|id| !chosen.contains(id));
            let steps = chosen.len();
            keep(cords(chosen), Cost::Nothing, gain, steps, format!("cords {feed}"), name);
        }

        // A strip, where cords wait for an outlet or would, if there were a feed to go to.
        if rack.power.strips.is_empty() || woken.contains(&feed) {
            continue;
        }
        let coverage = rack.power.coverage(feed);
        if coverage.cords <= coverage.outlets && waits.is_empty() {
            continue;
        }
        let strip = |devices: Vec<Id>| Change::Strip { rack: rack.rack.clone(), feed, devices };
        // Those that have a cord there already need nothing but the outlet.
        let alone = gain(&strip(Vec::new())).map(|gain| (Vec::new(), gain));
        let best = pick(&strip, &waits).into_iter().chain(alone).max_by_key(|(_, gain)| *gain);
        if let Some((devices, gain)) = best {
            let steps = devices.len() + 1;
            keep(strip(devices), Cost::Strip, gain, steps, format!("strip {feed}"), name);
        }
    }

    // A supply, for a unit that has a bay for one.
    for device in units.iter().filter(|d| takes_a_second(d)) {
        let feeds = Feed::BOTH.into_iter();
        for feed in
            feeds.filter(|f| rack.dark[f.other() as usize].contains(&device.id) && has_feed(sums, at, *f))
        {
            let change = Change::Supply { rack: rack.rack.clone(), feed, device: device.id.clone() };
            if let Some(gain) = gain(&change) {
                keep(change, Cost::Supply, gain, 1, format!("supply {feed}"), display_name(device));
            }
        }
    }
}

/// One supply, and an empty bay for another.
fn takes_a_second(device: &Device) -> bool {
    known_supplies(device) == 1 && device.parts.iter().any(|p| p.kind == PartKind::Supply && p.is_empty())
}

/// Whether there is such a feed in a rack: a strip on it, or something that is on it where no
/// strip is drawn.
fn has_feed(sums: &Sums, at: usize, feed: Feed) -> bool {
    let rack = &sums.racks[at];
    if !rack.power.strips.is_empty() {
        return rack.power.strips.iter().any(|s| s.load.feed == feed);
    }
    sums.document.devices.iter().any(|d| {
        d.rack_id.as_ref() == Some(&rack.rack)
            && (needs_power_cord(d) && feeds_of(d).contains(&feed)
                || (is_rack_ups(d) || is_pdu(d) && !is_transfer_switch(d)) && feed_of_source(d) == feed)
    })
}

/// Gear that has two supplies or a bay for a second, in racks where nothing says that there is
/// another feed. Nothing is promised for it, and it is not said either that nothing helps.
pub(crate) fn without_another_feed(sums: &Sums) -> usize {
    let racks = sums.racks.iter().enumerate();
    let of = |(at, rack): (usize, &Powered)| {
        let waits = |feed: Feed| {
            let dark = &rack.dark[feed.other() as usize];
            let gear = sums.document.devices.iter().filter(|d| dark.contains(&d.id));
            gear.filter(|d| known_supplies(d) > 1 || takes_a_second(d)).count()
        };
        Feed::BOTH.into_iter().filter(|f| !has_feed(sums, at, *f)).map(waits).sum::<usize>()
    };
    racks.filter(|(_, rack)| rack.power.strips.is_empty()).map(of).sum()
}

fn power_of(document: &Document, rack: &Id) -> Option<RackPower> {
    let own = document.racks.get(rack.as_str())?;
    // What [`nexmap_rack::Fleet`] has for one rack, without going through all the others.
    let gear: Vec<&Device> =
        document.devices.iter().filter(|d| has_slot(d) && d.rack_id.as_ref() == Some(rack)).collect();
    Some(RackPower::with_leads(own, &gear, &leads(document)))
}
