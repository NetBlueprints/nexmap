//! Putting broken rules right.
//!
//! A repair is worked out on a copy of the design and comes back as a list of what
//! it changes, what it leaves alone and why, and the design as it would be. Nothing
//! is guessed: where there is a real choice to make, it is left to the person.

use std::collections::{BTreeSet, HashMap, HashSet};

use nexmap_engine::{
    graph::Graph,
    ip::{Cidr, HostAllocator, parse_host},
    port_vlan::VlanSource,
    rules::{
        BuiltIn, NameTemplate, counted, evaluate, evaluate_rule, isolation_route, minimum,
        neighbours_playing, newly_broken, placement_subnets, plays, rule_label, wrong_ports,
    },
    topology::display_name,
};
use nexmap_model::{CustomRule, Device, Document, Id, Link, RuleKind};

use crate::{
    address,
    colour::parse_vlan_list,
    naming::name_for,
    resilience::{TwinPlan, add_twins, plan_hardening, plan_twin},
    text::{list_names, names_in_use, natural_cmp, plural},
};

/// Links added or removed by one repair. Each is tried against every rule.
const MOST_LINKS: usize = 100;
/// Devices tried as the other end of one new link.
const MOST_TRIED: usize = 12;
/// Rounds of mending what an earlier step of the same repair broke.
const ROUNDS: usize = 4;

/// One thing a repair does, in words, and what it does it to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub objects: Vec<Id>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Repair {
    pub title: String,
    pub changes: Vec<Change>,
    /// What stays as it is, and why.
    pub left: Vec<String>,
    /// The design with the changes made.
    pub document: Document,
}

/// Works out how to put one rule right. New links look like `pattern`.
pub fn repair_rule(doc: &Document, rule: &str, pattern: &Link) -> Repair {
    let mut work = Work::new(doc, pattern);
    work.run(vec![rule.to_owned()], None);
    work.finish(label_of(doc, rule))
}

/// Works out how to put right what one device breaks. More than one answer means
/// there is a choice, such as which link to remove.
pub fn repair_device(doc: &Document, rule: &str, device: &Id, pattern: &Link) -> Vec<Repair> {
    let isolation = doc.custom_rules.get(rule).filter(|r| r.kind == RuleKind::Isolation);
    if let Some(isolation) = isolation {
        let (cuts, _) = cuts(doc, isolation, device, 2);
        if cuts.len() > 1 {
            let one = |cut: Id| {
                let mut work = Work::new(doc, pattern);
                work.cut(&cut);
                work.mend(&HashSet::from([rule.to_owned()]));
                let title = work.changes.first().map(|c| c.text.clone()).unwrap_or_default();
                work.finish(title)
            };
            return cuts.into_iter().map(one).collect();
        }
    }
    let mut work = Work::new(doc, pattern);
    work.run(vec![rule.to_owned()], Some(device));
    vec![work.finish(label_of(doc, rule))]
}

/// Works out how to put every broken rule right.
pub fn repair_all(doc: &Document, pattern: &Link) -> Repair {
    let mut work = Work::new(doc, pattern);
    work.run(evaluate(doc).into_iter().map(|v| v.rule).collect(), None);
    work.finish("Fix the rules".to_owned())
}

fn label_of(doc: &Document, rule: &str) -> String {
    let built_in = BuiltIn::from_id(rule).map(|r| r.label().to_owned());
    built_in.or_else(|| doc.custom_rules.get(rule).map(rule_label)).unwrap_or_default()
}

/// Links are cut before any are added, devices are named before copies of them are
/// made, and they are put in their subnets before the rest are given addresses.
fn turn(doc: &Document, rule: &str) -> u8 {
    match (BuiltIn::from_id(rule), doc.custom_rules.get(rule).map(|r| &r.kind)) {
        (_, Some(RuleKind::Isolation)) => 0,
        (_, Some(RuleKind::Naming)) => 1,
        (_, Some(RuleKind::Count)) => 2,
        (_, Some(RuleKind::Connectivity)) => 3,
        (Some(BuiltIn::NoSinglePointOfFailure), _) => 4,
        (Some(BuiltIn::EveryDeviceNamed), _) => 5,
        (_, Some(RuleKind::Placement)) => 6,
        (Some(BuiltIn::EveryDeviceAddressed), _) => 7,
        _ => 8,
    }
}

struct Work<'a> {
    before: &'a Document,
    pattern: &'a Link,
    doc: Document,
    changes: Vec<Change>,
    left: Vec<String>,
}

impl<'a> Work<'a> {
    fn new(before: &'a Document, pattern: &'a Link) -> Self {
        Self { before, pattern, doc: before.clone(), changes: Vec::new(), left: Vec::new() }
    }

    fn finish(mut self, title: String) -> Repair {
        let start = evaluate(self.before);
        for v in newly_broken(&start, &evaluate(&self.doc)) {
            self.leave(format!("This would break “{}”, which is kept now: {}.", v.label, v.todo()));
        }
        Repair { title, changes: self.changes, left: self.left, document: self.doc }
    }

    fn did(&mut self, objects: impl IntoIterator<Item = Id>, text: String) {
        self.changes.push(Change { objects: objects.into_iter().collect(), text });
    }

    fn leave(&mut self, why: String) {
        if !self.left.contains(&why) {
            self.left.push(why);
        }
    }

    fn name(&self, id: &Id) -> String {
        self.doc.devices.get(id.as_str()).map_or("a missing device", display_name).to_owned()
    }

    fn run(&mut self, mut rules: Vec<String>, only: Option<&Id>) {
        rules.sort_by_key(|rule| turn(self.before, rule));
        for rule in &rules {
            self.step(rule, only);
        }
        self.mend(&rules.into_iter().collect());
    }

    /// Puts right what the repair itself broke, such as a copy without an address.
    fn mend(&mut self, tried: &HashSet<String>) {
        let start = evaluate(self.before);
        let mut tried = tried.clone();
        for _ in 0..ROUNDS {
            let mut next: Vec<String> =
                newly_broken(&start, &evaluate(&self.doc)).into_iter().map(|v| v.rule).collect();
            next.retain(|rule| !tried.contains(rule));
            if next.is_empty() {
                break;
            }
            next.sort_by_key(|rule| turn(self.before, rule));
            for rule in next {
                self.step(&rule, None);
                tried.insert(rule);
            }
        }
    }

    fn step(&mut self, id: &str, only: Option<&Id>) {
        if let Some(rule) = BuiltIn::from_id(id) {
            let broken = evaluate(&self.doc).into_iter().find(|v| v.rule == id);
            let Some(mut objects) = broken.map(|v| v.objects) else { return };
            objects.retain(|o| only.is_none_or(|only| o == only));
            return match rule {
                BuiltIn::NoSinglePointOfFailure => self.harden(only),
                BuiltIn::EveryDeviceNamed => self.name_all(&objects),
                BuiltIn::EveryDeviceAddressed => self.address_all(objects),
                BuiltIn::EverySubnetHasGateway => self.gateways(&objects),
            };
        }
        let Some(rule) = self.doc.custom_rules.get(id).cloned() else { return };
        let Some(broken) = evaluate_rule(&self.doc, &rule) else { return };
        let mut objects = broken.objects;
        objects.retain(|o| only.is_none_or(|only| o == only));
        match rule.kind {
            RuleKind::Count => self.count(&rule, broken.shortfall.unwrap_or(0)),
            RuleKind::Naming => self.naming(&rule, &objects),
            RuleKind::Placement => self.placement(&rule, &objects, only),
            RuleKind::Isolation => self.isolate(&rule, &objects),
            RuleKind::Connectivity => self.connect(&rule, &objects),
            RuleKind::Other(_) => {}
        }
    }

    fn harden(&mut self, only: Option<&Id>) {
        // A twin can show up another weak point behind the first.
        for _ in 0..ROUNDS {
            let mut plan = plan_hardening(&self.doc);
            if let Some(only) = only {
                plan.twins.retain(|t| t.device == *only);
                plan.external.retain(|id| id == only);
            }
            for id in &plan.external {
                let name = self.name(id);
                self.leave(format!("{name} is outside your design. A second provider is yours to choose."));
            }
            if plan.twins.is_empty() {
                break;
            }
            self.copy(&plan.twins);
        }
    }

    fn copy(&mut self, twins: &[TwinPlan]) {
        for (plan, id) in twins.iter().zip(add_twins(&mut self.doc, twins)) {
            let (copy, like) = (self.name(&id), self.name(&plan.device));
            let links = match plan.neighbours.len() {
                0 => String::new(),
                n => format!(", with its {}", plural(n, "link")),
            };
            self.did([id], format!("Add {copy} beside {like}{links}"));
        }
    }

    fn count(&mut self, rule: &CustomRule, missing: usize) {
        let word = rule.from_role.trim();
        let graph = Graph::new(&self.doc);
        let links = |d: &&Device| graph.position(d.id.as_str()).map_or(0, |i| graph.neighbours(i).len());
        let mut best: Option<(&Device, usize)> = None;
        for device in counted(&self.doc, word) {
            let links = links(&device);
            if best.is_none_or(|(_, most)| links > most) {
                best = Some((device, links));
            }
        }
        let Some((like, _)) = best else {
            return self.leave(format!("There is no “{word}” to copy yet. Add one first."));
        };
        let like = like.id.clone();
        let plan = plan_twin(&self.doc, &like)
            .unwrap_or_else(|| TwinPlan { device: like.clone(), neighbours: Vec::new() });
        self.copy(&vec![plan; missing]);
    }

    fn naming(&mut self, rule: &CustomRule, devices: &[Id]) {
        let pattern = rule.pattern.as_deref().unwrap_or_default().trim();
        let Some(template) = NameTemplate::new(pattern).filter(NameTemplate::can_generate) else {
            return self.leave(format!(
                "“{pattern}” does not say what the next name is. That takes one # and no *, so rename these yourself."
            ));
        };
        let mut taken = names_in_use(&self.doc);
        let mut number = 1;
        for id in self.in_reading_order(devices) {
            let name = loop {
                let Some(name) = template.generate(number) else { return };
                number += 1;
                if taken.insert(name.to_lowercase()) {
                    break name;
                }
            };
            self.rename(id, name);
        }
    }

    fn name_all(&mut self, devices: &[Id]) {
        let mut taken = names_in_use(&self.doc);
        for id in self.in_reading_order(devices) {
            let Some(device) = self.doc.devices.get(id.as_str()) else { continue };
            let label = crate::text::type_label(&device.device_type);
            let name = name_for(&self.doc, &device.device_type, device.role.as_deref(), label, &mut taken);
            self.rename(id, name);
        }
    }

    fn rename(&mut self, id: Id, name: String) {
        let Some(device) = self.doc.devices.get(id.as_str()) else { return };
        let text = match device.name.trim() {
            "" => format!("Name the unnamed {} {name}", device.device_type.label().to_lowercase()),
            old => format!("Rename {old} to {name}"),
        };
        self.doc.devices.update(id.as_str(), |d| d.name = name);
        self.did([id], text);
    }

    /// From the top left, so that numbers run the way the drawing is read.
    fn in_reading_order(&self, ids: &[Id]) -> Vec<Id> {
        let mut devices: Vec<&Device> =
            ids.iter().filter_map(|id| self.doc.devices.get(id.as_str())).collect();
        devices.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)).then_with(|| a.id.cmp(&b.id)));
        devices.into_iter().map(|d| d.id.clone()).collect()
    }

    fn address_all(&mut self, devices: Vec<Id>) {
        let plan = address::plan_addresses(&self.doc, Some(&devices.into_iter().collect()));
        if let Some(subnet) = &plan.new_subnet {
            self.did([], format!("Add the subnet {}", subnet.cidr));
        }
        for a in &plan.assignments {
            let name = self.name(&a.device);
            self.did([a.device.clone()], format!("Give {name} the address {}", a.address));
        }
        plan.apply(&mut self.doc);
        if !plan.unassigned.is_empty() {
            let names: Vec<String> = plan.unassigned.iter().map(|id| self.name(id)).collect();
            self.leave(format!("No subnet has a free address for {}.", list_names(&names)));
        }
    }

    fn gateways(&mut self, subnets: &[Id]) {
        let mut plan = address::plan_gateways(&self.doc);
        plan.retain(|g| subnets.contains(&g.subnet));
        let name = |id: &Id| {
            let subnet = self.doc.subnets.get(id.as_str());
            let named = subnet.and_then(|s| s.name.as_deref()).map(str::trim).filter(|n| !n.is_empty());
            named.or(subnet.map(|s| s.cidr.as_str())).unwrap_or_default().to_owned()
        };
        let set: Vec<(Id, String)> = plan
            .iter()
            .map(|g| (g.subnet.clone(), format!("Make {} the gateway of {}", g.gateway, name(&g.subnet))))
            .collect();
        let missing: Vec<String> =
            subnets.iter().filter(|id| !plan.iter().any(|g| g.subnet == **id)).map(name).collect();
        address::set_gateways(&mut self.doc, &plan);
        for (id, text) in set {
            self.did([id], text);
        }
        if !missing.is_empty() {
            self.leave(format!(
                "Nothing shows which address is the gateway of {}. Set it in the IP plan.",
                list_names(&missing)
            ));
        }
    }

    fn placement(&mut self, rule: &CustomRule, devices: &[Id], only: Option<&Id>) {
        let targets: Vec<_> = placement_subnets(&self.doc, rule)
            .into_iter()
            .map(|s| (Cidr::parse(&s.cidr), s.gateway.as_deref().and_then(parse_host)))
            .collect();
        let outside: Vec<Id> = devices
            .iter()
            .filter(|id| {
                let device = self.doc.devices.get(id.as_str());
                let ip = device.and_then(|d| d.management_ip.as_deref()).and_then(parse_host);
                !ip.is_some_and(|ip| targets.iter().any(|(range, _)| range.is_some_and(|r| r.contains(ip))))
            })
            .cloned()
            .collect();
        if !outside.is_empty() {
            let wanted = rule.subnet.as_deref().unwrap_or_default().trim();
            match targets[..] {
                [(Some(range), gateway)] => {
                    let mut free = HostAllocator::new(address::used(&self.doc));
                    let mut full = Vec::new();
                    for id in outside {
                        let name = self.name(&id);
                        let Some(ip) = free.next(range, gateway) else {
                            full.push(name);
                            continue;
                        };
                        let old = self.doc.devices.get(id.as_str()).and_then(|d| d.management_ip.clone());
                        let text = match old.as_deref().map(str::trim).filter(|old| !old.is_empty()) {
                            Some(old) => format!("Move {name} from {old} to {ip}"),
                            None => format!("Give {name} the address {ip}"),
                        };
                        self.doc.devices.update(id.as_str(), |d| d.management_ip = Some(ip.to_string()));
                        self.did([id], text);
                    }
                    if !full.is_empty() {
                        self.leave(format!("{range} has no free address for {}.", list_names(&full)));
                    }
                }
                [(None, _)] => self.leave(format!("The range of “{wanted}” cannot be read.")),
                [] => self.leave(format!("There is no subnet for “{wanted}”. Add it in the IP plan.")),
                _ => self.leave(format!(
                    "{} answer to “{wanted}”. Which one a device goes in is yours to choose.",
                    plural(targets.len(), "subnet")
                )),
            }
        }
        // The other half of a rule about a VLAN: what the switch port says.
        for wrong in wrong_ports(&self.doc, rule) {
            if only.is_some_and(|only| *only != wrong.device) {
                continue;
            }
            let (old, new) = (wrong.port.vlan, wrong.wanted);
            let name = self.name(&wrong.device);
            let text = format!("Change {} from VLAN {old} to VLAN {new}, for {name}", wrong.port.place);
            match &wrong.port.on {
                VlanSource::Port(at) => {
                    self.doc.devices.update(at.device_id.as_str(), |d| {
                        if let Some(port) = d.interfaces.iter_mut().find(|p| p.id == at.iface_id) {
                            port.vlan = Some(new);
                        }
                    });
                    self.did([at.device_id.clone()], text);
                }
                VlanSource::Link(id) => {
                    self.doc.links.update(id.as_str(), |l| l.vlan = Some(new.to_string()));
                    self.did([id.clone()], text);
                }
            }
        }
    }

    fn isolate(&mut self, rule: &CustomRule, devices: &[Id]) {
        let mut made = 0;
        for device in devices {
            // Cutting off one device often cuts off its neighbours too.
            while evaluate_rule(&self.doc, rule).is_some_and(|v| v.objects.contains(device)) {
                if made == MOST_LINKS {
                    return self.leave(format!("Only {MOST_LINKS} links are removed at a time."));
                }
                let (found, why) = cuts(&self.doc, rule, device, 1);
                let Some(link) = found.into_iter().next() else {
                    let name = self.name(device);
                    self.leave(match why {
                        NoCut::Locked => {
                            format!("The link that would cut {name} off is on a locked layer.")
                        }
                        NoCut::Needed => format!(
                            "No one link parts {name} from “{}” without breaking another rule or leaving another way round.",
                            rule.to_role.trim()
                        ),
                    });
                    break;
                };
                self.cut(&link);
                made += 1;
            }
        }
    }

    fn cut(&mut self, link: &Id) {
        let Some(gone) = self.doc.links.remove(link.as_str()) else { return };
        let (from, to) = (self.name(&gone.source_id), self.name(&gone.target_id));
        self.did(
            [gone.source_id.clone(), gone.target_id.clone()],
            format!("Remove the link from {from} to {to}"),
        );
    }

    fn connect(&mut self, rule: &CustomRule, devices: &[Id]) {
        let word = rule.to_role.trim();
        let wanted = minimum(rule).unwrap_or(0);
        let mut made = 0;
        for device in devices {
            loop {
                let missing = wanted.saturating_sub(neighbours_playing(&self.doc, device, &rule.to_role));
                if missing == 0 {
                    break;
                }
                if made == MOST_LINKS {
                    return self.leave(format!("Only {MOST_LINKS} links are added at a time."));
                }
                let Some(target) = self.best_end(rule, device) else {
                    let name = self.name(device);
                    let more = if missing == 1 { "one more" } else { "more" };
                    self.leave(format!(
                        "{name} needs {more} “{word}”, and none is left that it can join without breaking another rule."
                    ));
                    break;
                };
                self.join(device, &target);
                made += 1;
            }
        }
    }

    fn join(&mut self, from: &Id, to: &Id) {
        let link =
            Link { id: Id::new(), source_id: from.clone(), target_id: to.clone(), ..self.pattern.clone() };
        self.doc.links.insert(link);
        let (a, b) = (self.name(from), self.name(to));
        self.did([from.clone(), to.clone()], format!("Connect {a} to {b}"));
    }

    /// The device to connect to: the one with the fewest of the same role on it
    /// already, and never one whose link would break a rule that is kept now.
    fn best_end(&self, rule: &CustomRule, device: &Id) -> Option<Id> {
        let graph = Graph::new(&self.doc);
        let here = graph.position(device.as_str())?;
        let mine = graph.neighbours(here);
        let mut ends: Vec<(usize, &Device)> = graph
            .devices()
            .iter()
            .enumerate()
            .filter(|(i, d)| *i != here && plays(d, &rule.to_role) && mine.binary_search(i).is_err())
            .map(|(i, d)| {
                let on_it = graph.neighbours(i).into_iter();
                (on_it.filter(|n| plays(graph.devices()[*n], &rule.from_role)).count(), *d)
            })
            .collect();
        ends.sort_by(|(m, a), (n, b)| {
            m.cmp(n).then_with(|| natural_cmp(display_name(a), display_name(b))).then_with(|| a.id.cmp(&b.id))
        });
        let now = evaluate(&self.doc);
        ends.into_iter().take(MOST_TRIED).map(|(_, d)| &d.id).find_map(|end| {
            let mut trial = self.doc.clone();
            trial.links.insert(Link::new(device.clone(), end.clone(), self.pattern.layer_id.clone()));
            newly_broken(&now, &evaluate(&trial)).is_empty().then(|| end.clone())
        })
    }
}

/// Why no link could be removed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NoCut {
    Locked,
    Needed,
}

/// Links whose removal alone parts a device from what a rule keeps it from, the
/// device's own end first: cutting a guest's uplink walls it off before anything
/// that others share.
fn cuts(doc: &Document, rule: &CustomRule, device: &Id, most: usize) -> (Vec<Id>, NoCut) {
    let mut why = NoCut::Needed;
    let Some(path) = isolation_route(doc, rule, device) else { return (Vec::new(), why) };
    let now = evaluate(doc);
    let connectivity: Vec<&CustomRule> =
        doc.custom_rules.iter().filter(|r| r.kind == RuleKind::Connectivity).collect();
    // A link that a device has none to spare of, even when its rule is broken already.
    let needed = |a: &Id, b: &Id| {
        let (Some(from), Some(to)) = (doc.devices.get(a.as_str()), doc.devices.get(b.as_str())) else {
            return false;
        };
        connectivity.iter().any(|r| {
            plays(from, &r.from_role)
                && plays(to, &r.to_role)
                && minimum(r).is_some_and(|least| neighbours_playing(doc, a, &r.to_role) <= least)
        })
    };
    let mut between: HashMap<(&Id, &Id), Vec<&Link>> = HashMap::new();
    for link in doc.links.iter() {
        let (a, b) = (&link.source_id, &link.target_id);
        between.entry(if a < b { (a, b) } else { (b, a) }).or_default().push(link);
    }
    let mut found = Vec::new();
    for hop in path.windows(2) {
        if found.len() == most {
            break;
        }
        let [a, b] = hop else { continue };
        let links = between.get(&if a < b { (a, b) } else { (b, a) });
        // With two links side by side, cutting one changes nothing.
        let Some([link]) = links.map(Vec::as_slice) else { continue };
        if doc.layers.get(link.layer_id.as_str()).is_some_and(|l| l.locked) {
            why = NoCut::Locked;
            continue;
        }
        if needed(a, b) || needed(b, a) {
            continue;
        }
        let mut trial = doc.clone();
        trial.links.remove(link.id.as_str());
        let still = evaluate_rule(&trial, rule).is_some_and(|v| v.objects.contains(device));
        if !still && newly_broken(&now, &evaluate(&trial)).is_empty() {
            found.push(link.id.clone());
        }
    }
    (found, why)
}

/// A new number for a VLAN.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Renumber {
    pub vlan: Id,
    pub from: i64,
    pub to: i64,
}

/// Plans new numbers for VLANs that share one. The one listed first keeps the number.
/// Each of the rest takes the next one up that is free, so it stays near its kin.
///
/// Numbers used by ports, links or subnets count as taken even when no VLAN is listed
/// for them. VLAN 1 is every switch's default and 1002 to 1005 are reserved on many, so
/// those are never given out. A VLAN is left as it is when nothing is free, and none is
/// ever removed.
pub fn plan_vlan_numbers(doc: &Document) -> Vec<Renumber> {
    let mut taken: HashSet<i64> = HashSet::from([1, 1002, 1003, 1004, 1005]);
    taken.extend(doc.vlans.iter().map(|v| v.vlan_id));
    taken.extend(doc.subnets.iter().filter_map(|s| s.vlan_id));
    taken.extend(doc.devices.iter().flat_map(|d| &d.interfaces).filter_map(|i| i.vlan).map(i64::from));
    // A wide range, such as a trunk that carries everything, claims only what is listed.
    let known: BTreeSet<u16> = taken.iter().filter_map(|n| u16::try_from(*n).ok()).collect();
    for link in doc.links.iter() {
        let named = [&link.vlan, &link.native_vlan].into_iter().flatten();
        taken.extend(named.flat_map(|text| parse_vlan_list(text, &known)).map(i64::from));
    }
    let mut seen = HashSet::new();
    let mut plan = Vec::new();
    for vlan in doc.vlans.iter() {
        if seen.insert(vlan.vlan_id) {
            continue;
        }
        let from = vlan.vlan_id;
        let start = from.clamp(1, 4094);
        let Some(to) = (start + 1..=4094).chain(2..start).find(|n| !taken.contains(n)) else { continue };
        taken.insert(to);
        plan.push(Renumber { vlan: vlan.id.clone(), from, to });
    }
    plan
}

pub fn renumber_vlans(doc: &mut Document, plan: &[Renumber]) {
    for r in plan {
        doc.vlans.update(r.vlan.as_str(), |v| v.vlan_id = r.to);
    }
}

#[cfg(test)]
mod tests;
