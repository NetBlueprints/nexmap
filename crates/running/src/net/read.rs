//! Reading a design: cords, cables, and what runs and needs what.

use std::collections::{HashMap, HashSet};

use nexmap_engine::topology::{carries_network, carries_power};
use nexmap_model::{
    CableKind, Device, DeviceType, Document, Id, Need, PortRef, PowerFeed, Target, TargetKind,
};
use nexmap_rack::{
    Fleet,
    gear::{Feed, carries_a_feed, feed_of_source, is_pdu, is_power_port, is_rack_ups, is_transfer_switch},
    parts::supplies_needed,
    power::{RackPower, leads},
    trace::wired_through,
};

use super::{Goal, Kind, Lead, Net, Node, State, Upset, Want, back_ways};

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
        let fleet = Fleet::new(document);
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
        let recorded = leads(document);
        for rack in fleet.racks() {
            let gear = fleet.gear_in(rack.id.as_str());
            let power = RackPower::with_leads(rack, gear, &recorded);
            let dark = power.dark_now();
            let off: Vec<usize> = dark.iter().filter_map(|id| self.of(id)).collect();
            self.dark.extend(off);
            let backing = |feed| -> Vec<usize> {
                let on = |d: &&&Device| {
                    carries_a_feed(d) && (d.power_feed == Some(PowerFeed::Both) || feed_of_source(d) == feed)
                };
                gear.iter().filter(on).filter_map(|d| self.of(&d.id)).collect()
            };
            let backups = Feed::BOTH.map(|feed| (feed, backing(feed)));
            let behind = |feed| backups.iter().find(|b| b.0 == feed).map_or(&[][..], |b| b.1.as_slice());
            let strips: Vec<(Feed, usize)> = gear
                .iter()
                .filter(|d| is_pdu(d) && !is_transfer_switch(d))
                .filter_map(|d| Some((feed_of_source(d), self.of(&d.id)?)))
                .collect();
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
                if is_transfer_switch(device) {
                    // An input on each feed that there is, in what the racks have it in. With no
                    // strip in the rack both are in the wall.
                    if dark.contains(&device.id) {
                        continue;
                    }
                    let on = power.inputs.get(&device.id).map_or([false; 2], |(_, on)| *on);
                    for feed in Feed::BOTH.into_iter().filter(|f| on == [false; 2] || on[*f as usize]) {
                        let planned = power.input_on(&device.id, feed).filter(|_| on[feed as usize]);
                        let from = planned.and_then(|strip| self.of(strip)).unwrap_or(0);
                        found.push((from, node, input(feed as usize)));
                    }
                    continue;
                }
                if is_pdu(device) {
                    found.extend(behind(feed_of_source(device)).iter().map(|from| (*from, node, None)));
                    continue;
                }
                let mut count = 0;
                for cord in power.cords_of(&device.id) {
                    // One without an outlet carries nothing, as the racks have it.
                    if !power.is_live(cord) {
                        continue;
                    }
                    // Where none has an outlet it is in the same strip as the others, somehow.
                    let strip = cord.plug.as_ref().and_then(|p| self.of(&p.strip));
                    let strip = strip.or_else(|| strips.iter().find(|s| s.0 == cord.feed).map(|s| s.1));
                    let ups = || behind(cord.feed).first().copied();
                    let from = strip.or_else(ups).unwrap_or(0);
                    count += 1;
                    let supply = cord.supply.clone().or_else(|| (count > 1).then(|| Id::from("second")));
                    found.push((from, node, supply));
                }
                if count > 0 {
                    cords.insert(node, count);
                }
            }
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
        let mut over_cable = Vec::new();
        for wire in wires.iter().filter(|w| w.cable) {
            for (a, b) in [(wire.from, wire.to), (wire.to, wire.from)] {
                let says = wire.id.as_ref().is_some_and(|id| said.contains(id));
                let feeds = (takes(b) && is_switch(a)) || (says && gives(a) && !gives(b));
                if feeds && fed.insert(b) {
                    over_cable.push((a, b, wire.id.clone()));
                }
            }
        }
        for (from, to, id) in over_cable {
            self.cord(from, to, id, None);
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

    /// The network, as the design has it cabled and drawn.
    pub(super) fn data(&self, document: &Document) -> Vec<Lead> {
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
        for cable in document.rack_cables.iter().filter(|c| c.kind != Some(CableKind::Console)) {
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
        for link in document.links.iter().filter(|l| carries_network(l)) {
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
        self.outside = vec![false; count];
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
                    Some(Goal::Device(n) | Goal::Service(n) | Goal::Apart(n)) => self.hosts[own].push(n),
                    Some(Goal::Outside) => self.outside[own] = true,
                    None => {}
                }
            }
            self.wants[own] = self.read_needs(&service.needs);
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

    fn read_needs(&self, needs: &[Need]) -> Vec<Want> {
        let read = |need: &Need| Want {
            any: need.any_of.iter().filter_map(|t| self.goal(t)).collect(),
            least: need.at_least.map_or(1, |n| n.max(1) as usize),
            optional: need.is_optional(),
        };
        needs.iter().map(read).collect()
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

    /// Passes over what cannot be had even while everything works.
    pub(super) fn settle(&mut self, document: &Document) {
        let state = State::rest(self.nodes.len());
        let reach = self.reach(&state, &Upset::default());
        let mut unclear = Vec::new();
        let needs: Vec<(usize, &Vec<Need>)> = document
            .services
            .iter()
            .filter_map(|s| Some((self.of_service(&s.id)?, &s.needs)))
            .chain(self.people.iter().map(|p| p.node).zip(document.people.iter().map(|p| &p.needs)))
            .collect();
        for (own, needs) in needs {
            let mut wants = std::mem::take(&mut self.wants[own]);
            for (want, need) in wants.iter_mut().zip(needs) {
                let met: Vec<Goal> =
                    want.any.iter().copied().filter(|goal| self.is_met(own, *goal, &state, &reach)).collect();
                if met.is_empty() {
                    unclear.push((own, need.id.clone()));
                    // The way there is not drawn. It stops all the same when what it needs is gone.
                    for goal in &mut want.any {
                        if let Goal::Device(n) | Goal::Service(n) = *goal {
                            *goal = Goal::Apart(n);
                        }
                    }
                    want.any.retain(|goal| matches!(goal, Goal::Apart(n) if state.on(*n)));
                } else {
                    want.any = met;
                }
                want.least = want.least.min(want.any.len());
            }
            wants.retain(|w| w.least > 0);
            self.wants[own] = wants;
        }
        self.unclear = unclear;
    }
}
