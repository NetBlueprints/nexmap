//! What takes others with it when it fails alone, by the diagram and by Lifelines together. The first
//! page of a document and the score of a design go by this, so that neither denies what Lifelines says.

use std::collections::{HashMap, HashSet};

use nexmap_engine::{
    HealthReport,
    health::{SINGLE_POINT_COST, SinglePoint, is_at_provider, is_outside},
    topology::display_name,
};
use nexmap_model::{Device, Document, Id, Lifecycle};
use nexmap_plan::text::plural;
use nexmap_rack::trace::Wiring;

use crate::net::Planned;

use super::{Carries, Design, Key, Weights};

/// A device that takes others with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alone {
    pub device: Id,
    /// Devices that stop or are cut off with it: the larger number of the two.
    pub devices: usize,
    /// How many at a provider lose it too. They run on there and are not counted.
    pub theirs: usize,
    /// Services that stop with it.
    pub services: usize,
    /// How many of its devices the drawn network counts.
    drawn: usize,
}

/// All of them, the worst first.
#[derive(Clone, Debug, Default)]
pub struct Alones {
    pub all: Vec<Alone>,
    /// Something takes one other thing with it, and nothing takes more.
    pub little: bool,
    /// What takes others with it and is no device of one's own: the service or the provider that
    /// takes the most.
    pub beside: Option<String>,
    /// What is not written down, a sentence each: services that may stop or not, and what is behind the
    /// open ends of the cabling.
    pub open: Vec<String>,
    /// Services are among that.
    is_service_open: bool,
    of: usize,
}

impl Alones {
    /// `points` are those of the drawn network, which count devices that are only planned. Where there are
    /// some, those that hang on the power or on other cables are counted too, as the numbers of a switch
    /// and of a UPS stand in one list. Services are counted as Lifelines does: what is planned keeps none
    /// of them going yet. `None` when `stop` says so.
    pub fn new(
        document: &Document,
        points: &[SinglePoint],
        design: &Design,
        weights: &Weights,
        stop: &(dyn Fn() -> bool + Sync),
    ) -> Option<Self> {
        let mut with_planned: HashMap<Id, usize> = HashMap::new();
        if matches!(design.net.planned, Planned::Some(_)) {
            let there = Design::new(&as_if_there(document));
            for own in Weights::until(&there, stop)?.all {
                let device = there.things.get(own.thing).and_then(|t| t.key.device());
                with_planned.extend(device.map(|id| (id.clone(), own.dark + own.lost)));
            }
        }
        let mut out = Self::default();
        let mut by_id: HashMap<Id, Alone> = points
            .iter()
            .map(|p| {
                let own = Alone {
                    device: p.device.clone(),
                    devices: p.isolates,
                    theirs: p.theirs,
                    services: 0,
                    drawn: p.isolates,
                };
                (p.device.clone(), own)
            })
            .collect();
        for own in &weights.all {
            let Some(thing) = design.things.get(own.thing) else { continue };
            let id = &thing.key;
            let many = is_many(own);
            out.little |= own.services + own.dark + own.lost > 0;
            let device = id.device().and_then(|id| document.devices.get(id.as_str()));
            let is_beside = match device {
                Some(device) => is_outside(&device.device_type),
                None => matches!(id, Key::Service(_)),
            };
            if is_beside && many {
                out.beside.get_or_insert_with(|| thing.name.to_string());
            }
            let Some(device) = device.filter(|_| !is_beside) else { continue };
            if !many && !by_id.contains_key(&device.id) {
                continue;
            }
            let one = by_id.entry(device.id.clone()).or_insert_with(|| Alone {
                device: device.id.clone(),
                devices: 0,
                theirs: 0,
                services: 0,
                drawn: 0,
            });
            one.devices = one.devices.max(own.dark + own.lost);
            one.services = own.services;
        }
        for (id, devices) in with_planned {
            let is_ours = document.devices.get(id.as_str()).is_some_and(|d| !is_outside(&d.device_type));
            match by_id.get_mut(&id) {
                Some(one) => one.devices = one.devices.max(devices),
                None if devices > 1 && is_ours => {
                    by_id.insert(id.clone(), Alone { device: id, devices, theirs: 0, services: 0, drawn: 0 });
                }
                None => {}
            }
        }
        out.all = by_id.into_values().collect();
        let name = |a: &Alone| {
            let name = document.devices.get(a.device.as_str()).map_or("", display_name);
            (name.chars().count(), name.to_owned())
        };
        out.all.sort_by_cached_key(|a| {
            let most = a.devices.max(a.services);
            (std::cmp::Reverse((most, a.devices + a.services)), name(a), a.device.clone())
        });
        let ours = document
            .devices
            .iter()
            .filter(|d| !is_outside(&d.device_type) && !is_at_provider(&d.device_type));
        out.of = ours.count() + document.services.len();
        let services = weights.open_words(design);
        out.is_service_open = services.is_some();
        out.open.extend(services.into_iter().chain(behind(document, design.net.planned == Planned::All)));
        Some(out)
    }

    /// The same for a design that nobody has weighed yet. `None` when `stop` says so.
    pub fn of(document: &Document, points: &[SinglePoint], stop: &(dyn Fn() -> bool + Sync)) -> Option<Self> {
        let design = Design::new(document);
        let weights = Weights::until(&design, stop)?;
        Self::new(document, points, &design, &weights, stop)
    }

    /// The score of the drawn network, less what it does not know: a device that takes others with it
    /// there costs by the same measure as one on the diagram. So there is never a full score beside one.
    /// `None` where it would be high and it is not known whether services go on.
    pub fn score(&self, drawn: u8) -> Option<u8> {
        Some(self.lowered(drawn)).filter(|score| *score < HIGH || !self.is_service_open)
    }

    fn lowered(&self, drawn: u8) -> u8 {
        let others = self.of.saturating_sub(1).max(1);
        let more = self.all.iter().fold(0usize, |sum, a| {
            let all = a.devices + a.services;
            sum.saturating_add(all.saturating_sub(a.drawn).min(others))
        });
        let lost = more.saturating_mul(SINGLE_POINT_COST).div_ceil(others);
        drawn.saturating_sub(u8::try_from(lost).unwrap_or(u8::MAX))
    }

    /// "SRV-01 takes 15 services with it, SRV-03 6 services and 2 devices", of those that take more than
    /// the drawn network says. Nothing where it says it all.
    pub fn words(&self, document: &Document) -> Option<String> {
        const NAMED: usize = 3;
        let more: Vec<&Alone> = self.all.iter().filter(|a| a.devices > a.drawn || a.services > 0).collect();
        let (first, rest) = more.split_first()?;
        let name = |a: &Alone| {
            document.devices.get(a.device.as_str()).map_or_else(String::new, |d| display_name(d).to_owned())
        };
        let mut said = format!("{} takes {} with it", name(first), first.what());
        let named: Vec<String> =
            rest.iter().take(NAMED - 1).map(|a| format!("{} {}", name(a), a.what())).collect();
        let others = rest.len() - named.len();
        for (i, one) in named.iter().enumerate() {
            let is_last = others == 0 && i + 1 == named.len();
            said += if is_last { ", and " } else { ", " };
            said += one;
        }
        if others > 0 {
            said += &format!(", and {others} more take others too");
        }
        Some(format!("Lifelines knows more than the links on the diagram: {said}."))
    }

    /// Puts this into what Health says of the drawn network.
    pub fn add_to(&self, document: &Document, health: &mut HealthReport) {
        health.not_known = self.score(health.score).is_none();
        health.score = self.lowered(health.score);
        health.open.clone_from(&self.open);
        let known: HashSet<Id> = health.single_points.iter().cloned().collect();
        health.single_points.extend(self.all.iter().map(|a| a.device.clone()).filter(|d| !known.contains(d)));
        health.granted.extend(self.words(document));
    }
}

impl Alone {
    /// "15 services and 2 devices"
    pub fn what(&self) -> String {
        let some = |n: usize, one: &str| match n {
            0 => None,
            1 => Some(format!("1 {one}")),
            n => Some(format!("{n} {one}s")),
        };
        let all = [some(self.services, "service"), some(self.devices, "device")];
        all.into_iter().flatten().collect::<Vec<_>>().join(" and ")
    }
}

/// The design once every device that is planned is in use.
fn as_if_there(document: &Document) -> Document {
    let planned = document.devices.iter().filter(|d| d.status == Some(Lifecycle::Planned));
    let planned: Vec<Id> = planned.map(|d| d.id.clone()).collect();
    let mut whole = document.clone();
    for id in &planned {
        whole.devices.update(id.as_str(), |d| d.status = None);
    }
    whole
}

/// From here on a score says that a design is sound.
const HIGH: u8 = 80;

/// "What is behind 7 wall sockets is not written down."
fn behind(document: &Document, all_planned: bool) -> Option<String> {
    let is_used = |d: &Device| {
        d.status != Some(Lifecycle::Decommissioned) && (all_planned || d.status != Some(Lifecycle::Planned))
    };
    let mut sockets = 0;
    let mut panels: Vec<(&Device, usize)> = Vec::new();
    for end in Wiring::new(document).open_ends(is_used) {
        let Some(device) = document.devices.get(end.device_id.as_str()) else { continue };
        if device.device_type.is_wall_outlet() {
            sockets += 1;
        } else if let Some(own) = panels.iter_mut().find(|p| p.0.id == device.id) {
            own.1 += 1;
        } else {
            panels.push((device, 1));
        }
    }
    let ports = panels.iter().map(|p| p.1).sum();
    let on = match panels.as_slice() {
        [(one, _)] => display_name(one).to_owned(),
        all => plural(all.len(), "patch panel"),
    };
    let sockets = (sockets > 0).then(|| plural(sockets, "wall socket"));
    let ports = (ports > 0).then(|| format!("{} of {on}", plural(ports, "port")));
    let all: Vec<String> = sockets.into_iter().chain(ports).collect();
    (!all.is_empty()).then(|| format!("What is behind {} is not written down.", all.join(" and ")))
}

/// What a list of what stops the most has a line for: one thing alone is what anything takes with it.
pub fn is_many(own: &Carries) -> bool {
    own.services + own.dark + own.lost > 1
}
