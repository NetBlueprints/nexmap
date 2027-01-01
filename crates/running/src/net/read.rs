//! Reading a design: cords, cables, and what runs and needs what.

use std::collections::{BTreeSet, HashMap, HashSet};

use nexmap_engine::topology::{carries_network, carries_power};
use nexmap_model::{
    CableKind, Device, DeviceType, Document, Id, Interface, Need, Plug, PortRef, PowerFeed, Target,
    TargetKind,
};
use nexmap_rack::{
    Fleet,
    gear::{Feed, carries_a_feed, feed_of_source, is_pdu, is_power_port, is_rack_ups, is_transfer_switch},
    parts::{supplies_needed, supplies_of},
    power::{Leads, PowerCord, RackPower, is_outlet, leads, planned_feeds},
    trace::wired_through,
};

use super::{Goal, Kind, Lead, Net, NoPower, Node, Root, Status, Want, back_ways};

/// A design with one rack, and whatever can give it power.
fn only_rack(document: &Document, rack: &Id) -> Document {
    let mut out = Document::new("");
    out.racks.extend(document.racks.get(rack.as_str()).cloned());
    let is_part = |d: &&Device| d.rack_id.as_ref() == Some(rack) || d.device_type == DeviceType::Ups;
    out.devices.extend(document.devices.iter().filter(is_part).cloned());
    let is_there = |end: &PortRef| out.devices.get(end.device_id.as_str()).is_some();
    let cables = document.rack_cables.iter().filter(|c| is_there(&c.a_end) && is_there(&c.b_end));
    out.rack_cables.extend(cables.cloned());
    out
}

/// The racks without the gear that somebody has plugged in by hand. Its cords are where they are, so
/// the racks keep no outlet for them anywhere else, and one that is in a strip has taken its own, if
/// it counts. `None` where there is no such gear.
fn without_hand_made(document: &Document, counts: &dyn Fn(&Id) -> bool) -> Option<Document> {
    let is_gear = |id: &Id| {
        let own = document.devices.get(id.as_str());
        own.is_some_and(|d| d.rack_id.is_some() && d.device_type != DeviceType::Ups)
    };
    let plugs: Vec<&Plug> = document.plugs.iter().filter(|p| is_gear(&p.device_id)).collect();
    if plugs.is_empty() {
        return None;
    }
    let by_hand: HashSet<&Id> = plugs.iter().map(|p| &p.device_id).collect();
    let mut out = Document::new("");
    out.racks = document.racks.clone();
    out.locations = document.locations.clone();
    out.rack_cables = document.rack_cables.clone();
    let has_part = |d: &&Device| d.rack_id.is_some() || d.device_type == DeviceType::Ups;
    for device in document.devices.iter().filter(has_part).filter(|d| !by_hand.contains(&d.id)) {
        out.devices.insert(device.clone());
    }
    let cabled: HashSet<&PortRef> = document.rack_cables.iter().flat_map(|c| [&c.a_end, &c.b_end]).collect();
    for plug in plugs.iter().filter(|p| counts(&p.device_id)) {
        let source = plug.into_id.as_ref().and_then(|id| out.devices.get(id.as_str()));
        let Some(source) = source.filter(|d| d.device_type == DeviceType::Ups) else { continue };
        let is_free = |p: &&Interface| {
            let own = PortRef { device_id: source.id.clone(), iface_id: p.id.clone() };
            is_outlet(source, p) && !cabled.contains(&own)
        };
        // The one that is named, or else any.
        let mut free = source.interfaces.iter().filter(is_free);
        let named = free.clone().find(|p| Some(&p.id) == plug.outlet_id.as_ref());
        if let Some(port) = named.or_else(|| free.next_back()).map(|p| p.id.clone()) {
            let source = source.id.clone();
            out.devices.update(source.as_str(), |d| d.interfaces.retain(|p| p.id != port));
        }
    }
    Some(out)
}

/// What the cords in the racks have taken of the outlets of a strip or a UPS: the drawn ones, and
/// where the racks have put the others. What somebody has plugged in by hand is not among them.
pub(crate) fn in_outlets(document: &Document, source: &Device) -> HashMap<Id, Id> {
    let whole = without_hand_made(document, &|_| true);
    let whole = whole.as_ref().unwrap_or(document);
    let mut out = HashMap::new();
    for cable in document.rack_cables.iter() {
        for (own, far) in [(&cable.a_end, &cable.b_end), (&cable.b_end, &cable.a_end)] {
            if own.device_id == source.id {
                out.insert(own.iface_id.clone(), far.device_id.clone());
            }
        }
    }
    let recorded = leads(whole);
    let fleet = Fleet::new(whole);
    for rack in fleet.racks().iter().filter(|r| source.rack_id.as_ref().is_none_or(|own| *own == r.id)) {
        let power = RackPower::with_leads(rack, fleet.gear_in(rack.id.as_str()), &recorded);
        for cord in power.cords.iter().chain(power.into_switches()) {
            if let Some(plug) = cord.plug.as_ref().filter(|p| p.strip == source.id) {
                out.entry(plug.port.clone()).or_insert_with(|| cord.device.clone());
            }
        }
    }
    out
}

impl Net {
    pub(super) fn lead(&mut self, lead: Lead) {
        if lead.from != lead.to {
            self.leads.push(lead);
        }
    }

    pub(super) fn cord(&mut self, from: usize, to: usize, id: Option<Id>, supply: Option<Id>) {
        self.lead(Lead { from, to, power: true, cable: true, id, supply });
    }

    pub(super) fn power(&mut self, document: &Document, wires: &[Lead]) {
        let mut fed: HashSet<usize> = HashSet::new();
        let mut cords: HashMap<usize, usize> = HashMap::new();
        for plug in document.plugs.iter() {
            let Some(to) = self.of(&plug.device_id) else { continue };
            // What it was in may be gone. It is still in something.
            let from = plug.into_id.as_ref().and_then(|id| self.of(id)).filter(|n| *n != to).unwrap_or(0);
            self.cord(from, to, None, Some(plug.id.clone()));
            fed.insert(to);
            *cords.entry(to).or_default() += 1;
        }
        // In a rack, a UPS carries the strips on its feed, and the strips carry the gear. Which
        // feed that is somebody has to say: that it stands there says nothing of its cords. Once
        // it is said, all is on it that the racks count there.
        //
        // What is in use hangs on nothing that is not: of the outlets where nobody has drawn a cord it
        // has the first choice, among the strips that are there. What is planned finds its place as
        // it will be once all of it is built.
        let whole = without_hand_made(document, &|_| true);
        let whole = whole.as_ref().unwrap_or(document);
        let fleet = Fleet::new(whole);
        let recorded = leads(whole);
        let both = [Status::InUse, Status::Planned];
        let counts = |own| own == Status::InUse || self.status.contains(&own);
        let by_hand = both.map(|own| {
            let is_there = |id: &Id| self.of(id).is_none_or(|n| self.is_there_for(n, own));
            without_hand_made(document, &is_there).filter(|_| counts(own))
        });
        let there = [0, 1].map(|i| match &by_hand[i] {
            // What is in the racks may all be there, and something plugged in by hand not.
            Some(own) => self.only_there(own, &leads(own), both[i], &[]).or_else(|| Some(own.clone())),
            None if counts(both[i]) => self.only_there(whole, &recorded, both[i], &[]),
            None => None,
        });
        let there = [0, 1].map(|i| there[i].as_ref().map(|d| (d, Fleet::new(d), leads(d))));
        for rack in fleet.racks() {
            let gear = fleet.gear_in(rack.id.as_str());
            let all = RackPower::with_leads(rack, gear, &recorded);
            let powers = [0, 1].map(|i| {
                let (_, fleet, leads) = there[i].as_ref()?;
                let power = RackPower::with_leads(rack, fleet.gear_in(rack.id.as_str()), leads);
                let dark = power.dark_now();
                Some((power, dark))
            });
            let dark_all = all.dark_now();
            let is_used = |id: &Id| self.of(id).is_none_or(|n| self.status[n] == Status::InUse);
            let for_it = |id: &Id| powers[0].as_ref().filter(|_| is_used(id));
            let power_of = |id: &Id| for_it(id).map_or(&all, |p| &p.0);
            let is_dark = |id: &Id| for_it(id).map_or(&dark_all, |p| &p.1).contains(id);
            // What somebody has plugged in by hand has its power from there.
            let own =
                || gear.iter().filter_map(|d| Some((d, self.of(&d.id)?))).filter(|(_, n)| !fed.contains(n));
            let off: Vec<usize> = own().filter(|(d, _)| is_dark(&d.id)).map(|(_, n)| n).collect();
            // What is out of use may have the outlet that something planned waits for. Of that nothing is
            // said, but where it has none without that either.
            let why_of = |d: &Device, n: usize| match (self.status[n], &powers[1]) {
                (Status::Planned, Some((_, dark))) if !dark.contains(&d.id) => None,
                (Status::Planned, Some((power, _))) => self.why_dark(d, n, (power, &all)),
                _ => self.why_dark(d, n, (power_of(&d.id), &all)),
            };
            let of_it = own().filter(|(_, n)| off.contains(n));
            let mut why: Vec<(usize, Option<NoPower>)> = of_it.map(|(d, n)| (n, why_of(d, n))).collect();
            for (own, by_hand) in both.into_iter().zip(&by_hand) {
                let of_it: Vec<_> = why.iter_mut().filter(|w| self.status[w.0] == own).collect();
                if of_it.is_empty() {
                    continue;
                }
                let from = only_rack(by_hand.as_ref().unwrap_or(whole), &rack.id);
                let cords_there = leads(&from);
                let dark_with = |more: &[usize]| -> BTreeSet<Id> {
                    let there = self.only_there(&from, &cords_there, own, more);
                    let there = there.as_ref().unwrap_or(&from);
                    let fleet = Fleet::new(there);
                    let power = RackPower::with_leads(rack, fleet.gear_in(rack.id.as_str()), &leads(there));
                    power.dark_now()
                };
                self.name_all_absent(of_it, own, gear, (&all, &recorded), &dark_with);
            }
            let is_open = powers[0].as_ref().map_or(&all, |p| &p.0).is_open();
            let backing = |feed| -> Vec<usize> {
                let on = |d: &&&Device| {
                    carries_a_feed(d) && (d.power_feed == Some(PowerFeed::Both) || feed_of_source(d) == feed)
                };
                gear.iter().filter(on).filter_map(|d| self.of(&d.id)).collect()
            };
            let backups = Feed::BOTH.map(|feed| (feed, backing(feed)));
            let is_there = |from: usize, to: usize| {
                self.status[to] != Status::InUse || self.status[from] == Status::InUse
            };
            let behind = |feed, to: usize| {
                let own = backups.iter().filter(move |b| b.0 == feed).flat_map(|b| b.1.iter().copied());
                own.filter(move |from| is_there(*from, to))
            };
            let strips: Vec<(Feed, usize)> = gear
                .iter()
                .filter(|d| is_pdu(d) && !is_transfer_switch(d))
                .filter_map(|d| Some((feed_of_source(d), self.of(&d.id)?)))
                .collect();
            let is_cabled = |node: usize| {
                let own = self.nodes[node].device.as_ref();
                own.is_some_and(|id| !recorded.inputs_of(id).is_empty())
            };
            let mut found: Vec<(usize, usize, Option<Id>)> = Vec::new();
            for device in gear.iter() {
                let Some(node) = self.of(&device.id).filter(|n| !fed.contains(n)) else { continue };
                // What somebody has cabled comes before what the feeds say.
                let cabled = recorded.inputs_of(&device.id).iter().filter_map(|(d, _)| self.of(&d.id));
                let input = |n: usize| Some(Id::from(format!("input {}", n + 1).as_str()));
                let cabled: Vec<_> = cabled.enumerate().map(|(i, from)| (from, node, input(i))).collect();
                if !cabled.is_empty() {
                    found.extend(cabled);
                    continue;
                }
                if is_rack_ups(device) {
                    continue;
                }
                let power = power_of(&device.id);
                if is_transfer_switch(device) {
                    // An input on each feed that there is, in what the racks have it in. With no
                    // strip in the rack both are in the wall.
                    if is_dark(&device.id) {
                        continue;
                    }
                    let on = power.inputs.get(&device.id).map_or([false; 2], |(_, on)| *on);
                    let says_nothing = supplies_of(device).is_empty();
                    for feed in Feed::BOTH.into_iter().filter(|f| on == [false; 2] || on[*f as usize]) {
                        let planned = power.input_on(&device.id, feed).filter(|_| on[feed as usize]);
                        // One that says nothing of its inputs is in a strip or UPS of that feed, somehow.
                        let on_it = strips.iter().filter(|s| s.0 == feed && is_there(s.1, node));
                        let mut others = on_it.map(|s| s.1).chain(behind(feed, node));
                        let others = others.find(|n| says_nothing && on[feed as usize] && !is_cabled(*n));
                        let from = planned.and_then(|strip| self.of(strip)).or(others).unwrap_or(0);
                        found.push((from, node, input(feed as usize)));
                    }
                    continue;
                }
                if is_pdu(device) {
                    found.extend(behind(feed_of_source(device), node).map(|from| (from, node, None)));
                    continue;
                }
                // A cord that somebody has drawn into something that is not in use stays in that.
                let is_absent = |c: &&PowerCord| {
                    c.drawn
                        && c.plug.as_ref().and_then(|p| self.of(&p.strip)).is_some_and(|n| !is_there(n, node))
                };
                let kept = all.cords_of(&device.id).filter(is_absent);
                let kept: Vec<&PowerCord> = kept.filter(|_| powers[0].is_some()).collect();
                let is_kept = |c: &&PowerCord| kept.iter().any(|k| k.supply == c.supply);
                let mut count = 0;
                for cord in power.cords_of(&device.id).filter(|c| !is_kept(c)).chain(kept.iter().copied()) {
                    // One without an outlet carries nothing, as the racks have it.
                    let is_live = power.is_live(cord) || is_kept(&cord);
                    if !is_live {
                        continue;
                    }
                    // Where none has an outlet it is in the same strip as the others, somehow.
                    let strip = cord.plug.as_ref().and_then(|p| self.of(&p.strip));
                    let mut others = strips.iter().filter(|s| s.0 == cord.feed && is_there(s.1, node));
                    let strip = strip.or_else(|| others.next().map(|s| s.1));
                    let from = strip.or_else(|| behind(cord.feed, node).next()).unwrap_or(0);
                    count += 1;
                    let supply = cord.supply.clone().or_else(|| (count > 1).then(|| Id::from("second")));
                    found.push((from, node, supply));
                }
                if count > 0 {
                    cords.insert(node, count);
                }
            }
            self.no_power.extend(why.into_iter().filter_map(|(n, why)| Some((n, why?))));
            self.dark.extend(off);
            self.has_open_racks |= is_open;
            for (from, to, supply) in found {
                self.cord(from, to, None, supply);
                fed.insert(to);
            }
        }
        for device in document.devices.iter().filter(|d| !d.parts.is_empty()) {
            if let Some(node) = self.of(&device.id) {
                let had = cords.get(&node).copied().unwrap_or(1).max(1);
                self.supplies[node] = supplies_needed(device).clamp(1, had);
            }
        }
        // Access points, cameras and telephones take their power from the switch, over the
        // cable. So does whatever has a link that says so.
        let is_switch = |node: usize| {
            let id = self.nodes.get(node).and_then(|n| n.device.as_ref());
            id.and_then(|id| document.devices.get(id.as_str()))
                .is_some_and(|d| matches!(d.device_type, DeviceType::Switch | DeviceType::PoeInjector))
        };
        let takes = |node: usize| {
            let id = self.nodes.get(node).and_then(|n| n.device.as_ref());
            id.and_then(|id| document.devices.get(id.as_str())).is_some_and(|d| {
                matches!(d.device_type, DeviceType::AccessPoint | DeviceType::Camera | DeviceType::IpPhone)
            })
        };
        let said: HashSet<&Id> = document.links.iter().filter(|l| carries_power(l)).map(|l| &l.id).collect();
        let gives = |node: usize| {
            let id = self.nodes.get(node).and_then(|n| n.device.as_ref());
            id.and_then(|id| document.devices.get(id.as_str())).is_some_and(|d| {
                use DeviceType::{Firewall, Router, Switch};
                is_switch(node) || matches!(d.device_type, Switch | Router | Firewall)
            })
        };
        // Where the racks say that a port gives none, there is none.
        let refused: HashSet<(usize, usize)> = nexmap_rack::poe::refused(document)
            .iter()
            .filter_map(|(device, on)| Some((self.of(on)?, self.of(device)?)))
            .collect();
        let mut without: Vec<(usize, usize)> = Vec::new();
        let mut over_cable: Vec<(usize, usize, Option<Id>)> = Vec::new();
        for wire in wires.iter().filter(|w| w.cable) {
            for (a, b) in [(wire.from, wire.to), (wire.to, wire.from)] {
                // A run in the racks carries what the link says that it is.
                let drawn = wire.id.as_ref().and_then(|id| self.drawn_as.get(id)).into_iter().flatten();
                let says = wire.id.iter().chain(drawn).any(|id| said.contains(id));
                let is_refused = refused.contains(&(a, b)) && !says;
                if is_refused && !fed.contains(&b) {
                    without.push((a, b));
                }
                let feeds = !is_refused && ((takes(b) && is_switch(a)) || (says && gives(a) && !gives(b)));
                // Two cables from two switches are two supplies, and any of them will do.
                if feeds && !fed.contains(&b) && !over_cable.iter().any(|(x, y, _)| (*x, *y) == (a, b)) {
                    over_cable.push((a, b, wire.id.clone()));
                }
            }
        }
        for (from, to, id) in over_cable {
            fed.insert(to);
            self.cord(from, to, id, None);
        }
        for (from, to) in without {
            if fed.insert(to) {
                self.dark.push(to);
                self.no_power.insert(to, NoPower::NoPoe(from));
            }
        }
        // Everything else is in a socket in the wall.
        for node in 1..self.nodes.len() {
            let has_plug = matches!(
                self.nodes[node].kind,
                Kind::Gear { own_battery: false, .. } | Kind::Strip | Kind::Ups { .. }
            );
            // What found no outlet in its rack is not in the wall either.
            if has_plug && !fed.contains(&node) && !self.dark.contains(&node) {
                self.cord(0, node, None, None);
            }
        }
    }

    /// Whether something counts for what has this status: what is in use hangs on nothing that is only
    /// planned, and neither of them on what is out of use.
    fn is_there_for(&self, node: usize, own: Status) -> bool {
        match own {
            Status::InUse => self.status[node] == Status::InUse,
            Status::Planned => self.status[node] != Status::Out,
            Status::Out => true,
        }
    }

    /// Why something has no power in its rack: `now` is the power there as it counts for it, and
    /// `whole` with all that is planned or out of use as well.
    fn why_dark(
        &self,
        device: &Device,
        node: usize,
        (now, whole): (&RackPower, &RackPower),
    ) -> Option<NoPower> {
        let cords = |power: &RackPower| -> Vec<PowerCord> {
            let inputs = power.into_switches().iter().filter(|c| c.device == device.id);
            power.cords_of(&device.id).chain(inputs).cloned().collect()
        };
        let strips = cords(whole).into_iter().filter_map(|c| self.of(&c.plug?.strip));
        let mut absent: Vec<usize> = strips.filter(|s| !self.is_there_for(*s, self.status[node])).collect();
        absent.sort_unstable();
        absent.dedup();
        if !absent.is_empty() {
            return Some(NoPower::Absent(absent));
        }
        let mut waits: Vec<Feed> = cords(now).iter().filter(|c| c.plug.is_none()).map(|c| c.feed).collect();
        // One that says nothing of its inputs takes what it finds.
        if waits.is_empty() && is_transfer_switch(device) && supplies_of(device).is_empty() {
            waits.extend(Feed::BOTH);
        }
        waits.sort_unstable();
        waits.dedup();
        let is_full = |feed: &Feed| now.has_strip(*feed) && now.free_outlets(*feed) == 0;
        let has_none = |feed: &Feed| !whole.has_strip(*feed);
        match waits.as_slice() {
            [feed] if has_none(feed) => Some(NoPower::NoStrip(*feed)),
            [feed] if is_full(feed) => {
                Some(NoPower::Full((now.free_outlets(feed.other()) > 0).then_some(*feed)))
            }
            // With a feed that has no strip at all, it is the other one that it waits for.
            all if all.iter().any(is_full) && all.iter().all(|f| is_full(f) || has_none(f)) => {
                Some(NoPower::Full(None))
            }
            _ => None,
        }
    }

    /// Where gear would still have no power with what it is said to wait for, the others are named too:
    /// what that hangs on itself, and what the gear beside it waits for. Where it is only said that no
    /// outlet is left, and something planned would have one, that is named instead. `dark_with` gives
    /// what is dark in the rack with some things as if they were there for what has the status `own`.
    fn name_all_absent(
        &self,
        why: Vec<&mut (usize, Option<NoPower>)>,
        status: Status,
        gear: &[&Device],
        (whole, recorded): (&RackPower, &Leads),
        dark_with: &dyn Fn(&[usize]) -> BTreeSet<Id>,
    ) {
        let absent = |id: &Id| self.of(id).filter(|n| !self.is_there_for(*n, status));
        let all: Vec<usize> = why
            .iter()
            .filter_map(|w| if let Some(NoPower::Absent(own)) = &w.1 { Some(own.clone()) } else { None })
            .flatten()
            .collect();
        let in_rack = gear.iter().filter(|d| d.device_type == DeviceType::Ups);
        let in_rack: Vec<usize> = in_rack.filter_map(|d| absent(&d.id)).collect();
        if all.is_empty() && in_rack.is_empty() {
            return;
        }
        let is_planned = |n: &usize| self.status[*n] == Status::Planned;
        let planned: Vec<usize> = in_rack.iter().copied().filter(is_planned).collect();
        let mut known: HashMap<Vec<usize>, BTreeSet<Id>> = HashMap::new();
        for (node, why) in why {
            let Some(id) = self.nodes[*node].device.as_ref() else { continue };
            let mut is_dark = |more: &[usize]| {
                let mut more = more.to_vec();
                more.sort_unstable();
                more.dedup();
                known.entry(more).or_insert_with_key(|more| dark_with(more)).contains(id)
            };
            let own = match why {
                Some(NoPower::Absent(own)) => own.clone(),
                _ => Vec::new(),
            };
            if !is_dark(&own) {
                continue;
            }
            // What these are in, and so on.
            let mut behind = own.clone();
            let mut at = 0;
            while let Some(source) = behind.get(at).and_then(|n| self.nodes[*n].device.as_ref()) {
                let cabled = recorded.inputs_of(source).iter().map(|(from, _)| &from.id);
                let planned = whole.into_switches().iter().filter(|c| c.device == *source);
                let into = cabled.chain(planned.filter_map(|c| Some(&c.plug.as_ref()?.strip)));
                for from in into.filter_map(absent) {
                    if !behind.contains(&from) {
                        behind.push(from);
                    }
                }
                at += 1;
            }
            // An outlet on a strip that is out of use is no way out where the others are only full.
            let more = match why {
                Some(NoPower::Absent(_)) => [&behind, &all, &in_rack],
                Some(_) => [&planned; 3],
                None => [&planned, &planned, &in_rack],
            };
            let found = more.into_iter().filter(|more| !more.is_empty()).find_map(|more| {
                let with: Vec<usize> = own.iter().chain(more).copied().collect();
                (!is_dark(&with)).then_some(with)
            });
            // Only those that it takes.
            let Some(mut with) = found else { continue };
            with.sort_unstable();
            with.dedup();
            for n in with.clone() {
                let without: Vec<usize> = with.iter().copied().filter(|o| *o != n).collect();
                if !own.contains(&n) && !is_dark(&without) {
                    with = without;
                }
            }
            *why = Some(NoPower::Absent(with));
        }
    }

    /// The racks with only what is there for what has the status `own`, where something else stands there or gives power too. A supply
    /// that somebody has plugged into something that is not there is left out: it takes no outlet.
    /// Those of `more` count as if they were there.
    fn only_there(
        &self,
        document: &Document,
        recorded: &Leads,
        own: Status,
        more: &[usize],
    ) -> Option<Document> {
        let is_used = |id: &Id| self.of(id).is_none_or(|n| self.is_there_for(n, own) || more.contains(&n));
        let has_part = |d: &Device| d.rack_id.is_some() || d.device_type == DeviceType::Ups;
        if !document.devices.iter().any(|d| has_part(d) && !is_used(&d.id)) {
            return None;
        }
        let mut out = Document::new("");
        out.racks = document.racks.clone();
        out.locations = document.locations.clone();
        out.rack_cables = document.rack_cables.clone();
        for device in document.devices.iter().filter(|d| has_part(d) && is_used(&d.id)) {
            let is_gone = |part: &Id| {
                let mut ports = device.ports_of(part);
                let into = ports.find_map(|p| recorded.get(&device.id, &p.id));
                into.is_some_and(|(source, _)| !is_used(&source.id))
            };
            let supplies = supplies_of(device);
            let gone = supplies.iter().map(|s| &s.part.id).filter(|part| is_gone(part));
            let gone: Vec<Id> = gone.cloned().collect();
            if gone.is_empty() || is_pdu(device) || device.device_type == DeviceType::Ups {
                out.devices.insert(device.clone());
                continue;
            }
            if gone.len() == supplies.len() {
                continue;
            }
            // The others stay on the feeds that they had beside it.
            let mut own = device.clone();
            for (supply, feed) in supplies.iter().zip(planned_feeds(device, recorded)) {
                let feed = if feed == Feed::A { PowerFeed::A } else { PowerFeed::B };
                own.parts
                    .iter_mut()
                    .filter(|p| p.id == supply.part.id)
                    .for_each(|p| p.feed = Some(feed.clone()));
            }
            own.parts.retain(|p| !gone.contains(&p.id));
            own.interfaces.retain(|p| p.part_id.as_ref().is_none_or(|part| !gone.contains(part)));
            out.devices.insert(own);
        }
        Some(out)
    }

    /// The network, as the design has it cabled and drawn. A run in the racks between the two ends
    /// of a link is that link.
    pub(super) fn data(&mut self, document: &Document) -> Vec<Lead> {
        let mut wires = self.cabled(document);
        let pair = |l: &Lead| (l.from.min(l.to), l.from.max(l.to));
        let mut runs: HashMap<(usize, usize), Id> = HashMap::new();
        let mut in_racks: HashSet<usize> = HashSet::new();
        for wire in &wires {
            runs.entry(pair(wire)).or_insert_with(|| wire.id.clone().unwrap_or_default());
            in_racks.extend([wire.from, wire.to]);
        }
        for wire in self.drawn(document) {
            let Some(id) = wire.id.clone() else { continue };
            // What goes over the air has no cable to look for.
            if let Some(run) = runs.get(&pair(&wire)).filter(|_| wire.cable) {
                self.drawn_as.entry(run.clone()).or_default().push(id);
                continue;
            }
            if wire.cable && in_racks.contains(&wire.from) && in_racks.contains(&wire.to) {
                self.only_drawn.insert(id);
            }
            wires.push(wire);
        }
        wires
    }

    /// Notes which leads are drawn and not cabled, wherever they are in the list now.
    pub(super) fn find_doubtful(&mut self) {
        let is_open = |l: &Lead| !l.power && l.id.as_ref().is_some_and(|id| self.only_drawn.contains(id));
        self.doubtful = (0..self.leads.len()).filter(|i| is_open(&self.leads[*i])).collect();
    }

    /// The links of the diagram that a run in the racks is.
    pub fn drawn_as(&self, cable: &Id) -> &[Id] {
        self.drawn_as.get(cable).map_or(&[], Vec::as_slice)
    }

    /// The cables in the racks.
    fn cabled(&self, document: &Document) -> Vec<Lead> {
        self.wires(document, true)
    }

    /// The links of the diagram.
    fn drawn(&self, document: &Document) -> Vec<Lead> {
        self.wires(document, false)
    }

    fn wires(&self, document: &Document, racks: bool) -> Vec<Lead> {
        // A patch panel only passes a cable on, so what is on both sides of it is joined.
        let port = |end: &PortRef| {
            let device = document.devices.get(end.device_id.as_str())?;
            Some((device, device.interface(end.iface_id.as_str())?))
        };
        let is_panel = |id: &Id| {
            document.devices.get(id.as_str()).is_some_and(|d| d.device_type == DeviceType::PatchPanel)
        };
        // From each port of a panel, the other ends of what is in it.
        let mut in_panel: HashMap<PortRef, Vec<PortRef>> = HashMap::new();
        for cable in document.rack_cables.iter() {
            for (end, other) in [(&cable.a_end, &cable.b_end), (&cable.b_end, &cable.a_end)] {
                if is_panel(&end.device_id) {
                    in_panel.entry(end.clone()).or_default().push(other.clone());
                }
            }
        }
        // Where a cable that goes into a panel comes out, at devices.
        let through = |from: &PortRef, not: usize| -> Vec<usize> {
            let mut seen: HashSet<PortRef> = HashSet::from([from.clone()]);
            let mut next = vec![from.clone()];
            let mut out = Vec::new();
            while let Some(at) = next.pop() {
                let behind = port(&at)
                    .and_then(|(device, p)| wired_through(device, p))
                    .map(|p| PortRef { device_id: at.device_id.clone(), iface_id: p.id.clone() });
                for other in in_panel.get(&at).into_iter().flatten().cloned().chain(behind) {
                    if let Some(node) = self.of(&other.device_id) {
                        if node != not && !out.contains(&node) {
                            out.push(node);
                        }
                    } else if is_panel(&other.device_id) && seen.insert(other.clone()) {
                        next.push(other);
                    }
                }
            }
            out
        };
        let mut out: Vec<Lead> = Vec::new();
        let mut add = |from: usize, to: usize, cable: bool, id: &Id| {
            out.push(Lead { from, to, power: false, cable, id: Some(id.clone()), supply: None });
        };
        let gives_power = |end: &PortRef| port(end).is_some_and(|(device, port)| is_power_port(device, port));
        for cable in document.rack_cables.iter().filter(|c| racks && c.kind != Some(CableKind::Console)) {
            match [&cable.a_end, &cable.b_end].map(|e| self.of(&e.device_id)) {
                [Some(a), Some(b)] => {
                    if !gives_power(&cable.a_end) && !gives_power(&cable.b_end) {
                        add(a, b, true, &cable.id);
                    }
                }
                [Some(a), None] => through(&cable.b_end, a)
                    .into_iter()
                    .filter(|b| *b > a)
                    .for_each(|b| add(a, b, true, &cable.id)),
                [None, Some(b)] => through(&cable.a_end, b)
                    .into_iter()
                    .filter(|a| *a > b)
                    .for_each(|a| add(b, a, true, &cable.id)),
                _ => {}
            }
        }
        for link in document.links.iter().filter(|l| !racks && carries_network(l)) {
            let air = link.link_type.as_deref().is_some_and(|t| {
                ["wi-fi", "wifi", "wireless", "802.11"].iter().any(|w| t.eq_ignore_ascii_case(w))
            });
            let end = |device: &Id, port: &Option<Id>, not: usize| -> Vec<usize> {
                match (self.of(device), port) {
                    (Some(node), _) => vec![node],
                    (None, Some(port)) => {
                        through(&PortRef { device_id: device.clone(), iface_id: port.clone() }, not)
                    }
                    _ => Vec::new(),
                }
            };
            let near = self.of(&link.source_id).or(self.of(&link.target_id)).unwrap_or(usize::MAX);
            for a in end(&link.source_id, &link.source_iface_id, near) {
                for b in end(&link.target_id, &link.target_iface_id, near) {
                    add(a, b, !air, &link.id);
                }
            }
        }
        out
    }

    /// Takes out cords that lead round in a circle. Power that comes from nowhere but itself
    /// is none, and a strip that is plugged into itself is in the wall.
    pub(super) fn without_circles(&mut self) {
        let mut takes = vec![Vec::new(); self.nodes.len()];
        for (i, lead) in self.leads.iter().enumerate().filter(|(_, l)| l.power) {
            takes[lead.from].push((i, lead.to));
        }
        let gone = back_ways(&takes);
        if gone.is_empty() {
            return;
        }
        let mut lost = Vec::new();
        let mut index = 0;
        self.leads.retain(|lead| {
            let out = gone.contains(&index);
            index += 1;
            if out {
                lost.push(lead.to);
            }
            !out
        });
        for node in lost {
            if !self.leads.iter().any(|l| l.power && l.to == node) {
                self.cord(0, node, None, None);
            }
        }
    }

    /// Reads what runs where, and who needs what.
    pub(super) fn running(&mut self, document: &Document) {
        let count = self.nodes.len();
        self.hosts = vec![Vec::new(); count];
        self.outside = vec![None; count];
        self.through = vec![None; count];
        self.wants = vec![Vec::new(); count];
        for service in document.services.iter() {
            let (Some(own), Some(device)) =
                (self.of_service(&service.id), service.device_id.as_ref().and_then(|id| self.of(id)))
            else {
                continue;
            };
            // What is drawn as a box of its own runs somewhere else, or it is that box.
            let itself = service.runs_on.iter().any(|t| t.device_id() == service.device_id.as_ref());
            if !service.runs_on.is_empty() && !itself {
                self.twin.entry(device).or_insert(own);
            }
        }
        for service in document.services.iter() {
            let Some(own) = self.of_service(&service.id) else { continue };
            for target in &service.runs_on {
                match self.goal(target) {
                    Some(Goal::Device(n) | Goal::Service(n)) => self.hosts[own].push(n),
                    Some(Goal::Outside) => {
                        let at = self.hosts[own].len();
                        self.outside[own].get_or_insert(at);
                    }
                    None => {}
                }
            }
            self.through[own] =
                service.through_id.as_ref().and_then(|id| self.of_service(id)).filter(|door| *door != own);
            let mut wants = self.read_needs(&service.needs);
            // All that its data is on. Who can do with one of several says so in a need.
            let kept =
                service.data_on.iter().filter_map(|t| self.goal(t)).filter(|g| *g != Goal::Service(own));
            wants.extend(kept.map(|goal| Want { any: vec![goal], least: 1, optional: false }));
            self.wants[own] = wants;
        }
        for (i, person) in document.people.iter().enumerate() {
            let Some(own) = self.people.get(i).map(|p| p.node) else { continue };
            self.hosts[own] = person.devices.iter().filter_map(|d| self.of(d)).collect();
            self.people[i].at = self.hosts[own].first().copied();
            self.wants[own] = self.read_needs(&person.needs);
        }
        // Two that run on each other run nowhere that anybody could say.
        let mut carries: Vec<Vec<(usize, usize)>> = vec![Vec::new(); count];
        let mut ways = Vec::new();
        for (own, hosts) in self.hosts.iter().enumerate() {
            for host in hosts {
                carries[*host].push((ways.len(), own));
                ways.push((*host, own));
            }
        }
        for way in back_ways(&carries) {
            let (host, own) = ways[way];
            self.hosts[own].retain(|h| *h != host);
        }
        // A machine that is drawn on its own has its host's network too.
        let twins: Vec<(usize, usize)> = self.twin.iter().map(|(device, own)| (*device, *own)).collect();
        self.order = self.in_order();
        self.first = vec![Vec::new(); count];
        for own in self.order.clone() {
            if self.is_service(own) {
                self.first[own] = self.places_of(own);
            }
        }
        for node in self.order.clone() {
            let machine = self.first_machine(node);
            if let Some(Node { kind: Kind::Service(i), .. }) = self.nodes.get(node) {
                self.services[*i].machine = machine;
            }
        }
        let mut air: Vec<(usize, usize)> =
            twins.into_iter().filter_map(|(device, own)| Some((self.first_machine(own)?, device))).collect();
        air.sort_unstable();
        for (from, to) in air {
            self.lead(Lead { from, to, power: false, cable: false, id: None, supply: None });
        }
    }

    fn goal(&self, target: &Target) -> Option<Goal> {
        match target.kind {
            TargetKind::Internet => Some(Goal::Outside),
            TargetKind::Service => self.of_service(target.service_id()?).map(Goal::Service),
            TargetKind::Device => {
                let node = self.of(target.device_id()?)?;
                Some(self.twin.get(&node).map_or(Goal::Device(node), |own| Goal::Service(*own)))
            }
            TargetKind::Other(_) => None,
        }
    }

    /// Every place that a service can be at, as they are written down.
    fn places_of(&self, own: usize) -> Vec<Root> {
        let mut out: Vec<Root> = Vec::new();
        let mut add = |root: Root| {
            if !out.contains(&root) {
                out.push(root);
            }
        };
        for (n, host) in self.hosts[own].iter().enumerate() {
            if self.outside[own] == Some(n) {
                add(Root::Outside);
            }
            match self.nodes[*host].kind {
                Kind::Service(_) => self.first[*host].iter().for_each(|root| add(*root)),
                _ => add(Root::Device(*host)),
            }
        }
        if self.outside[own].is_some_and(|n| n >= self.hosts[own].len()) {
            add(Root::Outside);
        }
        if out.is_empty() {
            out.push(Root::Unknown);
        }
        out
    }

    /// What was only proposed, and what nothing fills, stops nobody.
    fn read_needs(&self, needs: &[Need]) -> Vec<Want> {
        let read = |need: &Need| {
            let any: Vec<Goal> = need.any_of.iter().filter_map(|t| self.goal(t)).collect();
            let least = need.at_least.map_or(1, |n| n.max(1) as usize).min(any.len());
            Want { any, least, optional: need.is_optional() }
        };
        needs.iter().filter(|n| n.suggested != Some(true)).map(read).filter(|w| !w.any.is_empty()).collect()
    }

    fn first_machine(&self, node: usize) -> Option<usize> {
        let mut at = *self.hosts.get(node)?.first()?;
        while matches!(self.nodes.get(at)?.kind, Kind::Service(_)) {
            at = *self.hosts.get(at)?.first()?;
        }
        Some(at)
    }

    /// Services and people, each after what it runs on.
    fn in_order(&self) -> Vec<usize> {
        let mut left: Vec<usize> = vec![0; self.nodes.len()];
        let mut carries: Vec<Vec<usize>> = vec![Vec::new(); self.nodes.len()];
        let is_ours = |n: usize| matches!(self.nodes[n].kind, Kind::Service(_) | Kind::Person(_));
        for (own, hosts) in self.hosts.iter().enumerate() {
            for host in hosts.iter().filter(|h| is_ours(**h)) {
                carries[*host].push(own);
                left[own] += 1;
            }
        }
        let mut order: Vec<usize> = (0..self.nodes.len()).filter(|n| is_ours(*n) && left[*n] == 0).collect();
        let mut at = 0;
        while let Some(node) = order.get(at).copied() {
            at += 1;
            for own in &carries[node] {
                left[*own] -= 1;
                if left[*own] == 0 {
                    order.push(*own);
                }
            }
        }
        order
    }

    /// Notes the needs that nothing meets as far as is drawn, even while everything works.
    pub(super) fn find_unclear(&mut self, document: &Document) {
        let mut out = Vec::new();
        let services = document.services.iter().filter_map(|s| Some((self.of_service(&s.id)?, &s.needs)));
        let people = self.people.iter().map(|p| p.node).zip(document.people.iter().map(|p| &p.needs));
        for (own, needs) in services.chain(people) {
            for need in needs.iter().filter(|n| n.suggested != Some(true)) {
                if !need.any_of.iter().filter_map(|t| self.goal(t)).any(|goal| self.is_drawn(own, goal)) {
                    out.push((own, need.id.clone()));
                }
            }
        }
        self.unclear = out;
    }
}
