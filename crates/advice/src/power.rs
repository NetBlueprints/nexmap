//! What would keep gear on when a feed fails: a spare supply on the other feed, a strip there
//! for it, or a second supply in a bay that waits for one.
//!
//! A UPS is not among them. In the test of a feed it goes down with its feed, so by the numbers
//! it never keeps anything on, and nothing may be promised that the test does not say. Nor is a
//! second supply for gear that says nothing of one: nobody can know that it takes it.

use std::collections::HashSet;

use nexmap_engine::{
    LengthUnit,
    fit::{Connector, Flow, connector},
    topology::display_name,
};
use nexmap_model::{Device, Document, Id, PartKind};
use nexmap_rack::{
    Feed,
    gear::{feed_of_source, feeds_of, has_slot, is_pdu, is_rack_ups, needs_power_cord},
    parts::supplies_of,
    power::{RackPower, leads},
};

use crate::{
    Change, Cost, Tried, Trouble,
    sums::{Sums, dark},
};

/// Units of one rack that are looked at one by one.
const MOST_UNITS: usize = 48;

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
        if rack.dark.iter().all(HashSet::is_empty) {
            continue;
        }
        in_rack(sums, i, found);
    }
    Some(())
}

fn in_rack(sums: &Sums, at: usize, found: &mut Vec<Tried>) {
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
    let today = sums.weigh_feeds(&sums.feeds);
    let name = sums.document.racks.get(rack.rack.as_str()).map_or("the rack", |r| r.name.as_str());
    let worth = |change: &Change| {
        let mut document = sums.document.clone();
        change.apply(&mut document, LengthUnit::default());
        let feeds = sums.feeds_with(at, &dark(&power_of(&document, &rack.rack)?));
        Some(today.saturating_sub(sums.weigh_feeds(&feeds))).filter(|worth| *worth > 0)
    };
    // Which feed it has to hold through: the one whose failure costs more.
    let trouble = |change: &Change| {
        let mut document = sums.document.clone();
        change.apply(&mut document, LengthUnit::default());
        let feeds = power_of(&document, &rack.rack).map(|p| sums.feeds_with(at, &dark(&p)));
        let saved = |feed: Feed| {
            let now = sums.weigh(&sums.feeds[feed as usize].all());
            now.saturating_sub(feeds.as_ref().map_or(0, |f| sums.weigh(&f[feed as usize].all())))
        };
        if saved(Feed::B) > saved(Feed::A) { Feed::B } else { Feed::A }
    };
    let mut keep = |change: Change, cost, worth, steps, kin: String, name: &str| {
        let trouble = Trouble::Feed(trouble(&change));
        found.push(Tried {
            small: false,
            change,
            cost,
            trouble,
            worth,
            only: None,
            note: None,
            steps,
            kin,
            name: name.to_owned(),
        });
    };

    // A cord that only has to be plugged in somewhere else.
    let spare: Vec<&Device> =
        units.iter().copied().filter(|d| known_supplies(d) > 1 && feeds_of(d).len() == 1).collect();
    let strips = |feed: Feed| rack.power.strips.iter().filter(|s| s.load.feed == feed).count();
    // Without a strip to go by, a feed is there if something is on it.
    let there = |feed: Feed| match rack.power.strips.is_empty() {
        false => strips(feed) > 0,
        true => sums.document.devices.iter().any(|d| {
            d.rack_id.as_ref() == Some(&rack.rack)
                && (needs_power_cord(d) && feeds_of(d).contains(&feed)
                    || (is_rack_ups(d) || is_pdu(d)) && feed_of_source(d) == feed)
        }),
    };
    for feed in Feed::BOTH.into_iter().filter(|f| there(*f)) {
        let from: Vec<&Device> = spare.iter().copied().filter(|d| feeds_of(d) == [feed.other()]).collect();
        let cords = |devices: Vec<Id>| Change::Cords { rack: rack.rack.clone(), feed, devices };
        let mut chosen: Vec<Id> = Vec::new();
        let mut best = 0;
        for device in from {
            let mut more = chosen.clone();
            more.push(device.id.clone());
            // One that finds no outlet, or is too much for the strip, stays where it is.
            if let Some(worth) = worth(&cords(more.clone())).filter(|worth| *worth > best) {
                (chosen, best) = (more, worth);
            }
        }
        if best > 0 {
            let steps = chosen.len();
            keep(cords(chosen), Cost::Nothing, best, steps, format!("cords {feed}"), name);
        }
    }

    // A strip, where cords wait for an outlet or would, if there were a feed to go to.
    for feed in Feed::BOTH.into_iter().filter(|_| !rack.power.strips.is_empty()) {
        let coverage = rack.power.coverage(feed);
        let short = coverage.units.len() > coverage.outlets;
        let devices: Vec<Id> = match strips(feed) {
            0 => spare.iter().filter(|d| feeds_of(d) == [feed.other()]).map(|d| d.id.clone()).collect(),
            _ => Vec::new(),
        };
        if !short && devices.is_empty() {
            continue;
        }
        let steps = devices.len() + 1;
        let change = Change::Strip { rack: rack.rack.clone(), feed, devices };
        if let Some(worth) = worth(&change) {
            keep(change, Cost::Strip, worth, steps, format!("strip {feed}"), name);
        }
    }

    // A supply, for a unit that has a bay for one.
    for device in units.iter().filter(|d| known_supplies(d) == 1) {
        let bay = device.parts.iter().any(|p| p.kind == PartKind::Supply && p.is_empty());
        let on = feeds_of(device);
        let Some(feed) = on.first().map(|f| f.other()).filter(|f| bay && there(*f)) else { continue };
        let change = Change::Supply { rack: rack.rack.clone(), feed, device: device.id.clone() };
        if let Some(worth) = worth(&change) {
            keep(change, Cost::Supply, worth, 1, format!("supply {feed}"), display_name(device));
        }
    }
}

fn power_of(document: &Document, rack: &Id) -> Option<RackPower> {
    let own = document.racks.get(rack.as_str())?;
    // What [`nexmap_rack::Fleet`] has for one rack, without going through all the others.
    let gear: Vec<&Device> =
        document.devices.iter().filter(|d| has_slot(d) && d.rack_id.as_ref() == Some(rack)).collect();
    Some(RackPower::with_leads(own, &gear, &leads(document)))
}
