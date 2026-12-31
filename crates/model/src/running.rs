//! What runs on what: finding it, and taking it out without leaving loose ends.
//!
//! A file may name things that are not in it, or say that two services run on each other.
//! Nothing here minds: what cannot be found is passed over, and every walk ends.

use std::collections::{HashMap, HashSet};

use crate::*;

/// Systems that a machine is run by: with one of them by itself on a machine, the rest runs on it.
pub const SYSTEMS: [&str; 19] = [
    "proxmox-ve",
    "vmware-esxi",
    "hyper-v",
    "xcp-ng",
    "hypervisor",
    "kvm-libvirt",
    "incus",
    "linux-server",
    "windows-server",
    "macos-server",
    "nas",
    "truenas",
    "synology-dsm",
    "qnap-qts",
    "unraid",
    "openmediavault",
    "opnsense",
    "pfsense",
    "openwrt",
];

/// Whether others usually run on a kind, so that it is shown as a place for them also while
/// it is empty.
pub fn carries_others(kind: &str) -> bool {
    SYSTEMS.contains(&kind)
        || ["virtual-machine", "container", "docker", "podman", "kubernetes", "k3s"].contains(&kind)
}

/// How much runs in a design. Whoever says a number takes it from here: a machine inside a
/// machine is a host, and what does something for somebody is a service.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub services: usize,
    pub hosts: usize,
}

/// What runs where, worked out once for a design.
pub struct Running<'a> {
    document: &'a Document,
    on_device: HashMap<&'a Id, Vec<&'a Service>>,
    on_service: HashMap<&'a Id, Vec<&'a Service>>,
    /// In nothing that is in the design.
    apart: Vec<&'a Service>,
}

/// Something that points at what is not there, or at itself. It is shown, and kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loose {
    /// The service, person or plug that says so.
    pub owner: Id,
    pub end: LooseEnd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LooseEnd {
    /// It runs on something that is gone.
    RunsOn,
    /// It runs on itself, by way of others or not.
    Loop,
    /// It needs something that is gone, or that nobody has named yet.
    Need,
    /// The device that is plugged in, or what it is plugged into, is gone.
    Plug,
}

impl<'a> Running<'a> {
    pub fn new(document: &'a Document) -> Self {
        let mut this =
            Self { document, on_device: HashMap::new(), on_service: HashMap::new(), apart: Vec::new() };
        for service in document.services.iter() {
            // It is shown once, where it is now. The others are where it can go.
            match document.host_of(service) {
                Some(Target { kind: TargetKind::Device, id: Some(id), .. }) => {
                    this.on_device.entry(id).or_default().push(service);
                }
                Some(Target { kind: TargetKind::Service, id: Some(id), .. }) => {
                    this.on_service.entry(id).or_default().push(service);
                }
                _ => this.apart.push(service),
            }
        }
        let by_order = |list: &mut Vec<&Service>| {
            list.sort_by(|a, b| a.order.unwrap_or(f64::MAX).total_cmp(&b.order.unwrap_or(f64::MAX)));
        };
        this.on_device.values_mut().chain(this.on_service.values_mut()).for_each(by_order);
        by_order(&mut this.apart);
        this
    }

    /// What runs straight on a device, in order.
    pub fn on_device(&self, device: &Id) -> &[&'a Service] {
        self.on_device.get(device).map_or(&[], Vec::as_slice)
    }

    /// What runs straight on a service, such as the containers of a virtual machine.
    pub fn on_service(&self, service: &Id) -> &[&'a Service] {
        self.on_service.get(service).map_or(&[], Vec::as_slice)
    }

    /// Whether it is there for others to run on.
    pub fn is_host(&self, service: &Service) -> bool {
        !self.on_service(&service.id).is_empty() || service.kind.as_deref().is_some_and(carries_others)
    }

    pub fn tally(&self) -> Tally {
        let hosts = self.document.services.iter().filter(|s| self.is_host(s)).count();
        Tally { services: self.document.services.len() - hosts, hosts }
    }

    /// What runs on the internet, or nobody has said where.
    pub fn apart(&self) -> &[&'a Service] {
        &self.apart
    }

    /// Everything on a device, however deep, with how deep it is. Each comes after what it
    /// runs on.
    pub fn all_on(&self, device: &Id) -> Vec<(usize, &'a Service)> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let mut next: Vec<(usize, &Service)> = self.on_device(device).iter().rev().map(|s| (0, *s)).collect();
        while let Some((depth, service)) = next.pop() {
            if seen.insert(&service.id) {
                out.push((depth, service));
                next.extend(self.on_service(&service.id).iter().rev().map(|s| (depth + 1, *s)));
            }
        }
        out
    }

    /// The way down from a service to the machine, the nearest first. The last is a device,
    /// the internet, or the service that nobody has given a place.
    pub fn way_down(&self, service: &Id) -> Vec<&'a Target> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let mut at = self.document.services.get(service.as_str());
        while let Some(host) = at.filter(|s| seen.insert(&s.id)).and_then(|s| self.document.host_of(s)) {
            out.push(host);
            at = host.service_id().and_then(|id| self.document.services.get(id.as_str()));
        }
        out
    }

    /// The device it runs on in the end.
    pub fn machine(&self, service: &Id) -> Option<&'a Device> {
        let last = self.way_down(service).into_iter().last()?;
        self.document.devices.get(last.device_id()?.as_str())
    }

    /// Everything that points at nothing or at itself.
    pub fn loose(&self) -> Vec<Loose> {
        let doc = self.document;
        let mut out = Vec::new();
        let mut say = |owner: &Id, end| out.push(Loose { owner: owner.clone(), end });
        let is_loose = |need: &Need| {
            need.any_of.is_empty() || need.any_of.iter().any(|t| t.kind.is_known() && !doc.has(t))
        };
        let looped = self.looped();
        for service in doc.services.iter() {
            if service.runs_on.iter().any(|t| t.kind.is_known() && !doc.has(t)) {
                say(&service.id, LooseEnd::RunsOn);
            }
            if looped.contains(&service.id) {
                say(&service.id, LooseEnd::Loop);
            }
            if service.needs.iter().any(is_loose) {
                say(&service.id, LooseEnd::Need);
            }
        }
        for person in doc.people.iter().filter(|p| p.needs.iter().any(is_loose)) {
            say(&person.id, LooseEnd::Need);
        }
        for plug in doc.plugs.iter() {
            let into = plug.into_id.as_ref().is_none_or(|id| doc.devices.contains(id.as_str()));
            if !into || !doc.devices.contains(plug.device_id.as_str()) {
                say(&plug.id, LooseEnd::Plug);
            }
        }
        out
    }

    /// Services that nothing carries because they run on each other.
    fn looped(&self) -> HashSet<&'a Id> {
        let mut state: HashMap<&Id, bool> = HashMap::new();
        let mut out = HashSet::new();
        for service in self.document.services.iter() {
            let mut way: Vec<&Id> = Vec::new();
            let mut at = Some(service);
            while let Some(one) = at {
                // `false` is on this very way.
                match state.get(&one.id) {
                    Some(false) => {
                        let from = way.iter().position(|id| **id == one.id).unwrap_or(0);
                        out.extend(way[from..].iter().copied());
                        break;
                    }
                    Some(true) => break,
                    None => {}
                }
                state.insert(&one.id, false);
                way.push(&one.id);
                let host = self.document.host_of(one).and_then(Target::service_id);
                at = host.and_then(|id| self.document.services.get(id.as_str()));
            }
            for id in way {
                state.insert(id, true);
            }
        }
        out
    }
}

impl TargetKind {
    fn is_known(&self) -> bool {
        !matches!(self, Self::Other(_))
    }
}

/// What goes when devices or services are taken out, to be told before it happens.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GoesWith {
    /// Services that run on what goes, and nowhere else. The ones that were asked for are
    /// not among them.
    pub services: Vec<Id>,
    /// Services and people that stay, and need something that goes.
    pub missed_by: Vec<Id>,
}

impl GoesWith {
    pub fn is_empty(&self) -> bool {
        self.services.is_empty() && self.missed_by.is_empty()
    }

    /// "DNS, Films, Mail and 3 more go with it. Photos and Sam need something that goes."
    /// Nothing when nothing else is touched.
    pub fn words(&self, document: &Document) -> Option<String> {
        const NAMED: usize = 3;
        let name = |id: &Id| {
            let service = document.services.get(id.as_str()).map(|s| s.name.clone());
            service.or_else(|| document.people.get(id.as_str()).map(|p| p.name.clone())).unwrap_or_default()
        };
        let list = |ids: &[Id]| {
            let mut names: Vec<String> = ids.iter().take(NAMED).map(name).collect();
            if let more @ 1.. = ids.len().saturating_sub(NAMED) {
                names.push(format!("{more} more"));
            }
            let last = names.pop().unwrap_or_default();
            if names.is_empty() { last } else { format!("{} and {last}", names.join(", ")) }
        };
        let mut out = Vec::new();
        if !self.services.is_empty() {
            let verb = if self.services.len() == 1 { "goes" } else { "go" };
            out.push(format!("{} {verb} with it.", list(&self.services)));
        }
        if !self.missed_by.is_empty() {
            let verb = if self.missed_by.len() == 1 { "needs" } else { "need" };
            out.push(format!("{} {verb} something that goes.", list(&self.missed_by)));
        }
        (!out.is_empty()).then(|| out.join(" "))
    }
}

impl Document {
    /// How many services and hosts there are. See [`Tally`].
    pub fn tally(&self) -> Tally {
        Running::new(self).tally()
    }

    /// Whether a target is in the design. The internet always is.
    pub fn has(&self, target: &Target) -> bool {
        match target.kind {
            TargetKind::Internet => true,
            TargetKind::Device => target.device_id().is_some_and(|id| self.devices.contains(id.as_str())),
            TargetKind::Service => target.service_id().is_some_and(|id| self.services.contains(id.as_str())),
            TargetKind::Other(_) => false,
        }
    }

    /// Where a service runs: the first place of its own that is in the design.
    pub fn host_of<'a>(&self, service: &'a Service) -> Option<&'a Target> {
        service.runs_on.iter().find(|t| self.has(t))
    }

    /// Whether a service can be put on a target without running on itself in the end.
    pub fn can_run_on(&self, service: &Id, target: &Target) -> bool {
        let mut seen = HashSet::new();
        let mut next = vec![target];
        while let Some(at) = next.pop() {
            let Some(id) = at.service_id() else { continue };
            if id == service {
                return false;
            }
            if seen.insert(id)
                && let Some(on) = self.services.get(id.as_str())
            {
                next.extend(&on.runs_on);
            }
        }
        self.has(target)
    }

    /// Everything that goes with devices and services that are taken out, by what runs on
    /// what: a service goes when no place is left for it.
    fn going(&self, devices: &HashSet<Id>, services: &HashSet<Id>) -> HashSet<Id> {
        let mut on: HashMap<&Id, Vec<&Service>> = HashMap::new();
        let mut going: HashSet<Id> = services.clone();
        let is_gone = |target: &Target, going: &HashSet<Id>| match target.kind {
            TargetKind::Device => target.id.as_ref().is_some_and(|id| devices.contains(id)),
            TargetKind::Service => target.id.as_ref().is_some_and(|id| going.contains(id)),
            _ => false,
        };
        let is_left = |service: &Service, going: &HashSet<Id>| {
            // A place of a kind that only a later version knows is a place too.
            let mut left = service.runs_on.iter().filter(|t| self.has(t) || !t.kind.is_known());
            left.any(|t| !is_gone(t, going))
        };
        let mut next: Vec<Id> = services.iter().cloned().collect();
        for service in self.services.iter() {
            for id in service.runs_on.iter().filter_map(Target::service_id) {
                on.entry(id).or_default().push(service);
            }
            let touched = service.runs_on.iter().any(|t| is_gone(t, &going));
            if touched && !is_left(service, &going) && going.insert(service.id.clone()) {
                next.push(service.id.clone());
            }
        }
        while let Some(gone) = next.pop() {
            for service in on.get(&gone).into_iter().flatten() {
                if !going.contains(&service.id) && !is_left(service, &going) {
                    going.insert(service.id.clone());
                    next.push(service.id.clone());
                }
            }
        }
        going
    }

    /// What goes with devices and services when they are taken out.
    pub fn goes_with(&self, devices: &HashSet<Id>, services: &HashSet<Id>) -> GoesWith {
        let going = self.going(devices, services);
        let gone = |t: &Target| {
            t.device_id().is_some_and(|id| devices.contains(id))
                || t.service_id().is_some_and(|id| going.contains(id))
        };
        let misses = |needs: &[Need]| needs.iter().any(|n| n.any_of.iter().any(gone));
        let left = self.services.iter().filter(|s| !going.contains(&s.id) && misses(&s.needs));
        let people = self.people.iter().filter(|p| misses(&p.needs));
        GoesWith {
            missed_by: left.map(|s| s.id.clone()).chain(people.map(|p| p.id.clone())).collect(),
            services: self
                .services
                .ids()
                .filter(|id| going.contains(*id) && !services.contains(*id))
                .cloned()
                .collect(),
        }
    }

    /// Takes services out, with what runs on them and nowhere else. See [`Self::goes_with`].
    pub fn remove_services(&mut self, gone: &HashSet<Id>) {
        self.remove_running(&HashSet::new(), gone);
    }

    /// Takes out what runs on devices that go, the services given, and whatever points at
    /// either. A need of which nothing is left stays, with the name of what filled it: that it
    /// is missing is worth knowing. So does data that was kept on something that goes.
    pub(crate) fn remove_running(&mut self, devices: &HashSet<Id>, services: &HashSet<Id>) {
        if self.services.is_empty() && self.people.is_empty() && self.plugs.is_empty() {
            return;
        }
        let going = self.going(devices, services);
        // What a need was for is known from what filled it.
        let mut kinds: HashMap<Id, String> = HashMap::new();
        let mut names: HashMap<Id, String> = HashMap::new();
        for service in self.services.iter().filter(|s| going.contains(&s.id)) {
            kinds.extend(service.kind.clone().map(|kind| (service.id.clone(), kind)));
            names.insert(service.id.clone(), service.name.clone());
        }
        for device in devices.iter().filter_map(|id| self.devices.get(id.as_str())) {
            names.insert(device.id.clone(), device.name.clone());
        }
        let name_of =
            |t: &Target| names.get(t.id.as_ref()?).map(|name| name.trim()).filter(|n| !n.is_empty());
        self.services.retain(|s| !going.contains(&s.id));
        self.plugs.retain(|p| !devices.contains(&p.device_id));
        let gone = |t: &Target| {
            t.device_id().is_some_and(|id| devices.contains(id))
                || t.service_id().is_some_and(|id| going.contains(id))
        };
        let gone_device = |id: &Option<Id>| id.as_ref().is_some_and(|id| devices.contains(id));
        let mend = |needs: &mut Vec<Need>| {
            needs.retain_mut(|need| {
                let had = need.any_of.len();
                let kind = need.any_of.iter().find_map(|t| kinds.get(t.service_id()?).cloned());
                let was: Vec<&str> = need.any_of.iter().filter(|t| gone(t)).filter_map(name_of).collect();
                let was = was.join(" or ");
                need.any_of.retain(|t| !gone(t));
                if need.any_of.len() < had && need.any_of.is_empty() {
                    // Nobody ever said that it is needed.
                    if need.suggested == Some(true) {
                        need.role = need.role.take().or(kind);
                        return need.role.is_some();
                    }
                    need.role = need.role.take().or(kind);
                    need.say_gone(&was);
                }
                true
            });
        };
        let touched: Vec<Id> = self
            .services
            .iter()
            .filter(|s| {
                let lists = [&s.runs_on, &s.data_on, &s.backup_to];
                gone_device(&s.device_id)
                    || s.through_id.as_ref().is_some_and(|id| going.contains(id))
                    || lists.into_iter().flatten().any(gone)
                    || s.needs.iter().flat_map(|n| &n.any_of).any(gone)
            })
            .map(|s| s.id.clone())
            .collect();
        for id in touched {
            self.services.update(id.as_str(), |s| {
                // Its data is needed as much as anything else, unless a need says so already.
                for lost in s.data_on.iter().filter(|t| gone(t)) {
                    if !s.needs.iter().any(|n| n.any_of.contains(lost)) {
                        let mut need = Need::new([]);
                        need.say_gone(name_of(lost).unwrap_or_default());
                        s.needs.push(need);
                    }
                }
                for list in [&mut s.runs_on, &mut s.data_on, &mut s.backup_to] {
                    list.retain(|t| !gone(t));
                }
                if gone_device(&s.device_id) {
                    s.device_id = None;
                }
                s.through_id.take_if(|id| going.contains(id));
                mend(&mut s.needs);
            });
        }
        let touched: Vec<Id> = self
            .people
            .iter()
            .filter(|p| {
                p.devices.iter().any(|d| devices.contains(d))
                    || p.needs.iter().flat_map(|n| &n.any_of).any(gone)
            })
            .map(|p| p.id.clone())
            .collect();
        for id in touched {
            self.people.update(id.as_str(), |p| {
                p.devices.retain(|d| !devices.contains(d));
                mend(&mut p.needs);
            });
        }
        // What was in a strip that goes is in the wall from now on.
        let pulled: Vec<Id> =
            self.plugs.iter().filter(|p| gone_device(&p.into_id)).map(|p| p.id.clone()).collect();
        for id in pulled {
            self.plugs.update(id.as_str(), |p| (p.into_id, p.outlet_id) = (None, None));
        }
    }

    /// Takes people out, and their names off what they look after.
    pub fn remove_people(&mut self, gone: &HashSet<Id>) {
        self.people.retain(|p| !gone.contains(&p.id));
        let kept: Vec<Id> = self
            .services
            .iter()
            .filter(|s| s.keepers.iter().any(|k| gone.contains(k)))
            .map(|s| s.id.clone())
            .collect();
        for id in kept {
            self.services.update(id.as_str(), |s| s.keepers.retain(|k| !gone.contains(k)));
        }
        let members: Vec<Id> = self
            .people
            .iter()
            .filter(|p| p.teams.iter().any(|t| gone.contains(t)))
            .map(|p| p.id.clone())
            .collect();
        for id in members {
            self.people.update(id.as_str(), |p| p.teams.retain(|t| !gone.contains(t)));
        }
    }
}

/// What stands in the notes of a need for a machine that is not in the design yet.
const FAR: &str = "Folders on ";

/// What follows, in the notes of a need, the name of something that has been deleted.
const GONE: &str = " (gone)";

impl Need {
    /// Keeps the name of what filled it, for whoever has to find another.
    fn say_gone(&mut self, name: &str) {
        let name = if name.is_empty() { "Something without a name" } else { name };
        let own = self.notes.as_deref().map(str::trim).filter(|n| !n.is_empty() && !n.ends_with(GONE));
        self.notes = Some(match own {
            Some(own) => format!("{own}: {name}{GONE}"),
            None => format!("{name}{GONE}"),
        });
    }

    /// Whether it names something that has been deleted, and nothing has taken its place.
    pub fn is_gone(&self) -> bool {
        self.any_of.is_empty() && self.notes.as_deref().is_some_and(|n| n.ends_with(GONE))
    }

    /// Forgets the name of what is gone, now that something else fills it.
    pub fn is_filled_again(&mut self) {
        let Some(words) = self.notes.as_deref().and_then(|n| n.strip_suffix(GONE)) else { return };
        // Somebody's own words stand before the name.
        self.notes = words.rsplit_once(": ").map(|(own, _)| own.to_owned());
    }

    /// For folders of a machine that is known by its address and is not in the design.
    pub fn far(host: &str, shares: &[&str]) -> Self {
        let shares: Vec<&str> = shares.iter().copied().filter(|s| !s.is_empty()).collect();
        let more = if shares.is_empty() { String::new() } else { format!(": {}", shares.join(", ")) };
        Self { role: Some("nfs-server".into()), notes: Some(format!("{FAR}{host}{more}")), ..Self::new([]) }
    }

    /// The address of that machine and its folders, while nothing fills the need.
    pub fn far_host(&self) -> Option<(&str, Vec<&str>)> {
        let words = self.notes.as_deref().filter(|_| self.any_of.is_empty())?.strip_prefix(FAR)?;
        let (host, shares) = words.split_once(": ").unwrap_or((words, ""));
        Some((host, shares.split(", ").filter(|s| !s.is_empty()).collect()))
    }
}

impl Document {
    /// The device with this address, or that is called this in the network.
    pub fn device_at(&self, host: &str) -> Option<&Device> {
        let host = host.trim();
        let bare = |a: &str| a.split('/').next().unwrap_or_default().trim().to_owned();
        let has = |a: &Option<String>| a.as_deref().is_some_and(|a| bare(a) == host);
        let by_address = |d: &&Device| has(&d.management_ip) || d.interfaces.iter().any(|p| has(&p.ip));
        let short = host.split('.').next().unwrap_or(host);
        let by_name = |d: &&Device| {
            let named = |n: &str| n.trim().eq_ignore_ascii_case(host) || n.trim().eq_ignore_ascii_case(short);
            named(&d.name) || d.hostname.as_deref().is_some_and(named)
        };
        let numbered = host.chars().all(|c| c.is_ascii_digit() || c == '.') || host.contains(':');
        self.devices
            .iter()
            .find(by_address)
            .or_else(|| self.devices.iter().filter(|_| !numbered).find(by_name))
    }

    /// The share of this name on a device, or the device itself when none is written down.
    pub fn share_on(&self, device: &Id, share: &str) -> Target {
        let running = Running::new(self);
        let own = share.trim().to_lowercase();
        let named =
            |s: &&Service| !own.is_empty() && s.name.trim().trim_start_matches('/').to_lowercase() == own;
        let found = running.all_on(device).into_iter().map(|(_, s)| s).find(named);
        found.map_or_else(|| Target::device(device.clone()), |s| Target::service(s.id.clone()))
    }

    /// Fills the needs of machines that have been added since.
    pub fn join_far(&mut self) {
        let mut found: Vec<(Id, Id, Vec<Target>)> = Vec::new();
        for service in self.services.iter() {
            for need in &service.needs {
                let Some((host, shares)) = need.far_host() else { continue };
                let Some(device) = self.device_at(host) else { continue };
                let mut all: Vec<Target> = shares.iter().map(|s| self.share_on(&device.id, s)).collect();
                if all.is_empty() {
                    all.push(Target::device(device.id.clone()));
                }
                found.push((service.id.clone(), need.id.clone(), all));
            }
        }
        for (service, need, all) in found {
            self.services.update(service.as_str(), |s| {
                s.needs.retain(|n| n.id != need);
                for target in all {
                    if !s.needs.iter().any(|n| n.any_of.contains(&target)) {
                        s.needs.push(Need::new([target]));
                    }
                }
            });
        }
    }

    /// "5 services use folders on 192.168.30.20, which is not in this design.", for each such
    /// machine. Whatever is said of what stops is too low while there is one.
    pub fn far_missing(&self) -> Vec<(String, Vec<Id>)> {
        let mut out: Vec<(String, Vec<Id>)> = Vec::new();
        for service in self.services.iter() {
            for (host, _) in service.needs.iter().filter_map(Need::far_host) {
                match out.iter_mut().find(|o| o.0 == host) {
                    Some(own) => own.1.push(service.id.clone()),
                    None => out.push((host.to_owned(), vec![service.id.clone()])),
                }
            }
        }
        out.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(&b.0)));
        out
    }
}

/// "5 services use folders on 192.168.30.20, which is not in this design."
pub fn far_words(host: &str, services: usize) -> String {
    let use_ = if services == 1 { "1 service uses".to_owned() } else { format!("{services} services use") };
    format!("{use_} folders on {host}, which is not in this design.")
}
