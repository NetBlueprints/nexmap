//! Lists for the person doing the work, as rows of text ready for a table or a
//! file.

use std::collections::{BTreeMap, HashMap, HashSet};

use nexmap_engine::{
    LengthUnit,
    fit::{
        Module,
        cable::{Facts, Family},
        connector,
    },
};
use nexmap_model::{Device, DeviceType, Document, Id, Interface, PortRef, PowerFeed, Rack, RackCable};

use crate::{
    Fleet,
    areas::{Rooms, area_of},
    cabling::Lanes,
    gear::{Feed, feed_of_source, figure, is_pdu, is_rack_ups, is_transfer_switch, positive},
    joining::{CableStock, facts, feed_of, planned_cords, small_parts},
    ordering,
    placement::Slot,
    power::{
        BOTH_FEEDS, Load, LoadState, NotInUse, Plug, PowerCord, RackPower, StripLoad, is_outlet, kilowatts,
        leads,
    },
    reconcile::{Settle, SettleError},
    trace::{Wiring, compare_with_diagram, is_a_cable},
};

/// Settle a difference without assigning a port or changing free text at an "Any port" end.
pub fn settle_line(
    document: &mut Document,
    way: &Settle,
    colour: &str,
    unit: LengthUnit,
) -> Result<(), SettleError> {
    let Settle::UsePorts { link, .. } = way else {
        return way.apply(document, colour, unit);
    };
    let old = document.links.get(link.as_str()).ok_or(SettleError::Gone)?;
    let source = old.source_iface_id.is_none().then(|| old.source_interface.clone());
    let target = old.target_iface_id.is_none().then(|| old.target_interface.clone());
    way.apply(document, colour, unit)?;
    if source.is_some() || target.is_some() {
        document.links.update(link.as_str(), |l| {
            if let Some(label) = source {
                (l.source_iface_id, l.source_interface) = (None, label);
            }
            if let Some(label) = target {
                (l.target_iface_id, l.target_interface) = (None, label);
            }
        });
    }
    Ok(())
}

/// What a list covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope<'a> {
    /// One rack, with every cable that has an end in it.
    Rack(&'a str),
    /// The racks of one area, by the id of its place, or those that have none.
    Area(Option<&'a str>),
    All,
}

impl Scope<'_> {
    pub(crate) fn covers(self, document: &Document, rack: &Id) -> bool {
        match self {
            Self::Rack(id) => rack.as_str() == id,
            Self::Area(place) => document
                .racks
                .get(rack.as_str())
                .is_some_and(|rack| area_of(document, rack).map(|l| l.id.as_str()) == place),
            Self::All => true,
        }
    }

    /// Whether a device is in it. One that has no place yet still has to be bought, so all racks have
    /// every device.
    pub(crate) fn has(self, document: &Document, device: &Device) -> bool {
        let is_in = |rack| self.covers(document, rack);
        self == Self::All || device.ru.is_some() && device.rack_id.as_ref().is_some_and(is_in)
    }

    /// The racks it covers, in row order.
    pub fn racks<'a>(self, fleet: &Fleet<'a>) -> Vec<&'a Rack> {
        fleet.racks().iter().copied().filter(|r| self.covers(fleet.document, &r.id)).collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CableRow {
    pub cable: Id,
    pub colour: String,
    pub label: String,
    /// "sw-01:Gi1/0/1"
    pub from: String,
    pub to: String,
    pub from_rack: String,
    /// "U20" or "U20–U21"
    pub from_units: String,
    pub to_rack: String,
    pub to_units: String,
    /// "to IDF-2" in one rack's list, "MDF → IDF-2" otherwise. Empty for a cable
    /// that stays in its rack.
    pub cross_rack: String,
    /// The rooms of the two ends, as far as they are known.
    pub from_area: String,
    pub to_area: String,
    /// One number when both ends agree, "10/20" when they do not.
    pub vlan: String,
    /// The number alone, in the unit asked for.
    pub length: String,
    /// That is an estimate of NexMap.
    pub is_estimated: bool,
    /// "Power cord, C14 to C13"
    pub kind: String,
    pub family: Family,
    /// Whether the kind is what somebody said, and not worked out.
    pub kind_said: bool,
    /// The modules at its ends: "SFP+ copper module, 10G (10GBASE-T) in sw-01:Te1/1".
    pub modules: String,
    /// The feed a power cord is on.
    pub feed: String,
    /// The managers it runs through.
    pub route: String,
    /// The notes of its ports, which often say what hangs there: "Till 1".
    pub port_note: String,
    /// What somebody says about the cable itself.
    pub note: String,
    /// "HQ/28/MDF/sw-01/Gi1/0/1", when the design has locations.
    pub from_path: String,
    pub to_path: String,
    between: bool,
}

impl CableRow {
    /// Its length for paper: "3 m", or "about 3 m" for an estimate. Empty if it has none.
    pub fn length_words(&self, unit: LengthUnit) -> String {
        match self.length.as_str() {
            "" => String::new(),
            number if self.is_estimated => format!("about {number} {}", unit.short()),
            number => format!("{number} {}", unit.short()),
        }
    }

    /// Whether it runs from one area to another.
    pub fn is_between(&self) -> bool {
        self.between
    }

    /// Both notes, for one column.
    pub fn notes(&self) -> String {
        [&self.port_note, &self.note]
            .map(String::as_str)
            .into_iter()
            .filter(|n| !n.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

/// The notes of the two ports of a cable in one line. One that both have is said once.
pub fn port_notes(ports: [Option<&Interface>; 2]) -> String {
    let mut all: Vec<String> = ports.into_iter().flatten().map(|p| in_a_line(&p.notes)).collect();
    all.retain(|note| !note.is_empty());
    all.dedup();
    all.join(" · ")
}

fn in_a_line(note: &Option<String>) -> String {
    note.as_deref().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Every cable, in file order. In one rack's list that rack's end comes first.
pub fn cable_rows(document: &Document, scope: Scope, unit: LengthUnit) -> Vec<CableRow> {
    let fleet = Fleet::new(document);
    let lanes = Lanes::new(&fleet);
    let wiring = Wiring::new(document);
    let rooms = Rooms::new(&fleet);
    let mounted = |end: &PortRef| fleet.device(&end.device_id).filter(|d| fleet.is_mounted(d));
    let rack_of = |end: &PortRef| mounted(end).and_then(|d| document.racks.get(d.rack_id.as_ref()?.as_str()));
    let covered = |c: &&RackCable| {
        scope == Scope::All
            || [&c.a_end, &c.b_end].iter().any(|e| rack_of(e).is_some_and(|r| scope.covers(document, &r.id)))
    };
    let mut paths = Paths::new(document);

    let mut rows = Vec::new();
    for cable in document.rack_cables.iter().filter(covered) {
        let (mut near, mut far) = (&cable.a_end, &cable.b_end);
        if scope != Scope::All {
            let at_home = |end| rack_of(end).is_some_and(|r| scope.covers(document, &r.id));
            if !at_home(near) && at_home(far) {
                std::mem::swap(&mut near, &mut far);
            }
        }
        let port = |end: &PortRef| wiring.port(end).map(|(_, p)| p);
        let name = |end: &PortRef| {
            let port = port(end).map_or("missing port", |p| p.name.as_str());
            format!("{}:{port}", fleet.name(&end.device_id))
        };
        let rack = |end: &PortRef| rack_of(end).map_or(String::new(), |r| r.name.clone());
        let units = |end: &PortRef| mounted(end).map_or(String::new(), |d| Slot::of(d).units());
        let cross_rack = match (rack_of(near), rack_of(far)) {
            (Some(a), Some(b)) if a.id != b.id => {
                if matches!(scope, Scope::Rack(_)) {
                    format!("to {}", b.name)
                } else {
                    format!("{} → {}", a.name, b.name)
                }
            }
            _ => String::new(),
        };
        let area = |end: &PortRef| rooms.name(&end.device_id).unwrap_or_default();
        let vlan = match (port(near).and_then(|p| p.vlan), port(far).and_then(|p| p.vlan)) {
            (Some(a), Some(b)) if a != b => format!("{a}/{b}"),
            (a, b) => a.or(b).map_or(String::new(), |v| v.to_string()),
        };
        let mut path = |end: &PortRef| match (fleet.device(&end.device_id), port(end)) {
            (Some(device), Some(port)) => {
                paths.of(device).map_or(String::new(), |p| format!("{p}/{}", port.name))
            }
            _ => String::new(),
        };
        let known = facts(document, cable);
        rows.push(CableRow {
            cable: cable.id.clone(),
            colour: cable.color.clone(),
            label: cable.label.clone().unwrap_or_default(),
            from_path: path(near),
            to_path: path(far),
            from: name(near),
            to: name(far),
            from_rack: rack(near),
            from_units: units(near),
            to_rack: rack(far),
            to_units: units(far),
            cross_rack,
            between: rooms.are_apart(&near.device_id, &far.device_id),
            from_area: area(near),
            to_area: area(far),
            vlan,
            length: cable.length_ft.map_or(String::new(), |feet| unit.number(feet)),
            is_estimated: cable.is_estimated() == Some(true),
            kind: known.as_ref().filter(|f| f.kind.is_some()).map_or(String::new(), Facts::words_in_list),
            family: known.as_ref().map_or(Family::Unknown, Facts::family),
            kind_said: cable.kind.is_some(),
            modules: [near, far]
                .into_iter()
                .filter_map(|end| {
                    let module = port(end)?.module.as_deref()?.trim();
                    let module = Module::find(module).map_or(module, |m| m.name);
                    (!module.is_empty()).then(|| format!("{module} in {}", name(end)))
                })
                .collect::<Vec<_>>()
                .join("; "),
            feed: match known.as_ref().map(Facts::family) {
                Some(Family::Power) => feed_of(document, cable).map_or(String::new(), |f| f.to_string()),
                _ => String::new(),
            },
            route: lanes.describe(&fleet, &cable.id),
            port_note: port_notes([port(near), port(far)]),
            note: in_a_line(&cable.notes),
        });
    }
    rows
}

/// Full paths of places, racks and devices, such as "HQ/28/MDF/sw-01".
struct Paths<'a> {
    document: &'a Document,
    places: HashMap<Id, String>,
}

impl<'a> Paths<'a> {
    fn new(document: &'a Document) -> Self {
        Self { document, places: HashMap::new() }
    }

    fn place(&mut self, id: &Id) -> String {
        if let Some(path) = self.places.get(id) {
            return path.clone();
        }
        let mut names = Vec::new();
        let mut seen = HashSet::new();
        let mut next = Some(id);
        // A damaged file can have places inside each other.
        while let Some(place) =
            next.filter(|id| seen.insert(*id)).and_then(|id| self.document.locations.get(id.as_str()))
        {
            let code = place.code.as_deref().filter(|c| !c.trim().is_empty());
            names.push(code.unwrap_or(&place.name));
            next = place.parent_id.as_ref();
        }
        names.reverse();
        let path = names.join("/");
        self.places.insert(id.clone(), path.clone());
        path
    }

    /// `None` when the design has no locations, since a path says nothing then.
    fn of(&mut self, device: &Device) -> Option<String> {
        if self.document.locations.is_empty() {
            return None;
        }
        let rack = device.rack_id.as_ref().and_then(|r| self.document.racks.get(r.as_str()));
        let place = rack.and_then(|r| r.location_id.as_ref()).or(device.location_id.as_ref());
        let mut path = place.map(|p| self.place(p)).unwrap_or_default();
        for name in rack.map(|r| &r.name).into_iter().chain([&device.name]) {
            if !path.is_empty() {
                path.push('/');
            }
            path += name;
        }
        Some(path)
    }
}

/// A device's place in full, such as "HQ/28/MDF/sw-01". `None` without locations.
pub fn device_path(document: &Document, device: &Device) -> Option<String> {
    Paths::new(document).of(device)
}

#[derive(Clone, Debug, PartialEq)]
pub struct PowerCordRow {
    pub rack: String,
    pub device: String,
    pub units: String,
    pub feed: String,
    /// The strip, or "no free outlet", or "no strip on feed B" where there is none to have one.
    pub strip: String,
    pub outlet: String,
    /// The cable, once somebody has drawn it.
    pub cable: Option<Id>,
    /// "drawn", "planned" where nobody has drawn it and the outlet is the one it counts as in, or
    /// "not plugged in" for the second input of a transfer switch, with the outlet to put it in.
    pub cord: &'static str,
}

/// Where every power cord plugs in, for racks that have strips. In a rack without any, power has
/// not been planned yet. Strips, UPS units and transfer switches have cords as well: after the
/// gear come those that somebody has drawn, or that a switch has to have.
pub fn power_cord_rows(document: &Document, scope: Scope) -> Vec<PowerCordRow> {
    let fleet = Fleet::new(document);
    let leads = leads(document);
    let ends = |c: &RackCable| [&c.a_end, &c.b_end].map(|e| (e.device_id.clone(), e.iface_id.clone()));
    let in_port: HashMap<(Id, Id), &Id> =
        document.rack_cables.iter().flat_map(|c| ends(c).map(|end| (end, &c.id))).collect();
    let mut rows = Vec::new();
    for rack in scope.racks(&fleet) {
        let power = RackPower::with_leads(rack, fleet.gear_in(rack.id.as_str()), &leads);
        if power.strips_and_switches().next().is_none() {
            continue;
        }
        let source = |d: &&Device| is_pdu(d) || is_rack_ups(d);
        let into_source = |d: &Device| {
            let on = leads.inputs_of(&d.id).iter().map(|(from, port)| (*from, *port));
            let cord = |(from, port): (&Device, &Id)| PowerCord {
                device: d.id.clone(),
                supply: None,
                // Which feed that is stands in its strip.
                feed: if leads.feeds_on(&from.id) == [false, true] { Feed::B } else { Feed::A },
                plug: Some(Plug {
                    strip: from.id.clone(),
                    port: port.clone(),
                    outlet: from.interface(port.as_str()).map_or(String::new(), |p| p.name.clone()),
                }),
                drawn: true,
            };
            on.map(cord).collect::<Vec<_>>()
        };
        let sources: Vec<PowerCord> =
            fleet.gear_in(rack.id.as_str()).iter().copied().filter(source).flat_map(into_source).collect();
        let into_switches = power.into_switches().iter().filter(|c| !c.drawn);
        for cord in power.cords.iter().chain(into_switches).chain(&sources) {
            let Some(device) = fleet.device(&cord.device) else { continue };
            let (strip, outlet) = match &cord.plug {
                Some(plug) => (fleet.name(&plug.strip).to_owned(), plug.outlet.clone()),
                // Nothing says where it goes, with only a transfer switch drawn.
                None if power.strips.is_empty() => continue,
                None if power.finds_no_outlet(cord) => ("no free outlet".to_owned(), String::new()),
                // Beside an input that is drawn, one that is not counts as nothing. The outlet is
                // the one to put it in.
                None if power.has_strip(cord.feed) => match power.outlet_for(cord) {
                    Some(plug) => (fleet.name(&plug.strip).to_owned(), plug.outlet.clone()),
                    None => ("not plugged in".to_owned(), String::new()),
                },
                None => (format!("no strip on feed {}", cord.feed), String::new()),
            };
            rows.push(PowerCordRow {
                rack: rack.name.clone(),
                device: device.name.clone(),
                units: Slot::of(device).units(),
                feed: power.feed_label(cord),
                strip,
                outlet,
                cable: cord.plug.as_ref().filter(|_| cord.drawn).and_then(|plug| {
                    in_port.get(&(plug.strip.clone(), plug.port.clone())).map(|id| (*id).clone())
                }),
                cord: match cord {
                    c if c.drawn => "drawn",
                    c if c.plug.is_some() => "planned",
                    c if power.outlet_for(c).is_some() => "not plugged in",
                    _ => "",
                },
            });
        }
    }
    rows
}

#[derive(Clone, Debug, PartialEq)]
pub struct PowerSourceRow {
    pub rack: String,
    /// A strip, or the UPS units backing a feed.
    pub source: String,
    pub feed: String,
    /// "16 A × 230 V · 3.68 kW", or empty without a rating.
    pub rating: String,
    /// "1.20 kW · 58%"
    pub load: String,
    /// The load if the other feed fails.
    pub failover: String,
    pub status: String,
}

fn status(load: &Load, verb: &str) -> String {
    let other = load.feed.other();
    match load.state() {
        LoadState::Unrated => "no rating".into(),
        LoadState::Fine => "fine".into(),
        LoadState::High => "past 80%".into(),
        LoadState::HighOnFailure => format!("past 80% if {other} fails"),
        LoadState::FailsOnFailure => format!("{verb} if {other} fails"),
        LoadState::Over => "over its rating".into(),
    }
}

/// What to say beside the loads when a feed fails: how much of what they count is not in use.
pub fn power_not_in_use(document: &Document, scope: Scope) -> Option<String> {
    let (fleet, leads) = (Fleet::new(document), leads(document));
    let mut all = NotInUse::default();
    for rack in scope.racks(&fleet) {
        all.join(&RackPower::with_leads(rack, fleet.gear_in(rack.id.as_str()), &leads).not_in_use);
    }
    all.words()
}

/// Every strip, feed A first, then the rated UPS units on each feed, with their
/// load now and if the other feed fails.
pub fn power_source_rows(document: &Document, scope: Scope) -> Vec<PowerSourceRow> {
    let fleet = Fleet::new(document);
    let leads = leads(document);
    let mut rows = Vec::new();
    for rack in scope.racks(&fleet) {
        let power = RackPower::with_leads(rack, fleet.gear_in(rack.id.as_str()), &leads);
        let mut add = |source: String, load: &Load, rating: String, verb, feed: String| {
            rows.push(PowerSourceRow {
                rack: rack.name.clone(),
                source,
                feed,
                rating,
                load: load.describe(load.normal),
                failover: load.describe(load.failover),
                status: status(load, verb),
            });
        };
        // A UPS with a rating is listed with those of its feed.
        let listed = |s: &&StripLoad| !s.is_ups || !power.ups.iter().any(|u| u.units.contains(&s.strip));
        let mut strips: Vec<_> = power.strips.iter().filter(listed).collect();
        strips.sort_by_key(|s| s.load.feed);
        for strip in strips {
            let rating = strip.load.rated.map(|w| format!("{} · {}", strip.rating, kilowatts(w)));
            let feed = strip.load.feed.to_string();
            add(strip.name.clone(), &strip.load, rating.unwrap_or_default(), "trips", feed);
        }
        for strip in power.switches.iter().map(|s| &s.strip) {
            let rating = strip.load.rated.map(|w| format!("{} · {}", strip.rating, kilowatts(w)));
            let rating = rating.unwrap_or_default();
            add(strip.name.clone(), &strip.load, rating, "trips", BOTH_FEEDS.into());
        }
        for ups in &power.ups {
            let rating = format!("UPS · {} output", kilowatts(ups.load.rated.unwrap_or(0.)));
            add(ups.names.join(" + "), &ups.load, rating, "overloads", ups.load.feed.to_string());
        }
        // One without a feed or a rating is there all the same, and nothing can be said of its load.
        let is_told = |d: &Device| {
            power.strips.iter().any(|s| s.strip == d.id) || power.ups.iter().any(|u| u.units.contains(&d.id))
        };
        for ups in fleet.gear_in(rack.id.as_str()).iter().filter(|d| is_rack_ups(d) && !is_told(d)) {
            let output = positive(ups.rated_watts);
            let status = match (&ups.power_feed, output) {
                (None, _) => "no feed chosen",
                (_, None) => "no rating",
                _ => "on both feeds",
            };
            rows.push(PowerSourceRow {
                rack: rack.name.clone(),
                source: ups.name.clone(),
                feed: match ups.power_feed {
                    None | Some(PowerFeed::Both) => String::new(),
                    _ => feed_of_source(ups).to_string(),
                },
                rating: output.map_or(String::new(), |w| format!("UPS · {} output", kilowatts(w))),
                load: String::new(),
                failover: String::new(),
                status: status.into(),
            });
        }
    }
    rows
}

/// One line of a bill of materials: units of the same make, model and kind.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialRow {
    pub quantity: usize,
    pub vendor: String,
    pub model: String,
    pub device_type: DeviceType,
    /// "Switch", "Power strip"
    pub kind: String,
    /// What the library calls it, such as "48-port PoE switch, 4 uplinks".
    pub known_as: String,
    /// For the whole line.
    pub watts: f64,
    pub weight_kg: f64,
    /// Only when every unit in the line has a price.
    pub price_usd: Option<f64>,
}

impl MaterialRow {
    /// Its make and model, or as much of what it is as the design says.
    pub fn name(&self) -> String {
        let what = if self.model.is_empty() { &self.known_as } else { &self.model };
        format!("{} {what}", self.vendor).trim().to_owned()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Materials {
    /// The racks and cabinets, by what they are. They are not in the quantity.
    pub racks: Vec<(String, usize)>,
    pub rows: Vec<MaterialRow>,
    pub quantity: usize,
    pub watts: f64,
    pub weight_kg: f64,
    /// The sum of the prices there are.
    pub price_usd: f64,
    /// Units that have a price. Fewer than `quantity` means the sum is not whole.
    pub priced: usize,
    /// The modules in the ports, by name.
    pub modules: Vec<(String, usize)>,
    /// The cables, by what they are and how long. After those that are drawn come the power cords
    /// that the plan counts on.
    pub cables: Vec<CableStock>,
    /// Things of the project that stand outside what the list covers.
    pub elsewhere: usize,
    /// Links on the diagram without a cable behind them, which nothing here counts.
    pub uncabled: usize,
    /// Power strips whose own cord nobody has drawn, see [`strips_without_cord`].
    pub loose_strips: usize,
}

impl Materials {
    pub fn is_empty(&self) -> bool {
        self.racks.is_empty() && self.rows.is_empty() && self.modules.is_empty() && self.cables.is_empty()
    }

    /// What is not in the list and has to be said beside it.
    pub fn left_out(&self, scope: Scope) -> Vec<String> {
        elsewhere_words(scope, self.elsewhere).into_iter().chain(self.not_counted()).collect()
    }

    /// What has to be bought or drawn and is not in the list.
    pub fn not_counted(&self) -> Vec<String> {
        not_counted(self.uncabled, self.loose_strips)
    }
}

/// What a list says of the things that stand outside what it covers.
pub fn elsewhere_words(scope: Scope, elsewhere: usize) -> Option<String> {
    let place = if matches!(scope, Scope::Rack(_)) { "this rack" } else { "this room" };
    match elsewhere {
        0 => None,
        1 => Some(format!("1 thing outside {place} is not in this list.")),
        n => Some(format!("{n} things outside {place} are not in this list.")),
    }
}

fn not_counted(uncabled: usize, loose_strips: usize) -> Vec<String> {
    let uncabled = match uncabled {
        0 => None,
        1 => Some("1 link on the diagram has no cable yet, and is not counted.".to_owned()),
        n => Some(format!("{n} links on the diagram have no cable yet, and are not counted.")),
    };
    uncabled.into_iter().chain(strip_cords_words(loose_strips)).collect()
}

/// The power strips that are in no other outlet as far as anybody has drawn. Whether that cord goes
/// into a UPS or into the wall is known to nobody, and so it is not among the planned ones.
pub fn strips_without_cord(document: &Document, scope: Scope) -> usize {
    let is_strip = |d: &&Device| is_pdu(d) && !is_transfer_switch(d);
    let is_here = |d: &&Device| {
        matches!(scope, Scope::All) || d.rack_id.as_ref().is_some_and(|r| scope.covers(document, r))
    };
    let fed: HashSet<&Id> = document
        .rack_cables
        .iter()
        .flat_map(|c| [&c.a_end, &c.b_end])
        .filter(|end| {
            let strip = document.devices.get(end.device_id.as_str()).filter(is_strip);
            let port = strip.and_then(|d| Some((d, d.interface(end.iface_id.as_str())?)));
            port.is_some_and(|(d, p)| connector(d, p).is_power() && !is_outlet(d, p))
        })
        .map(|end| &end.device_id)
        .collect();
    document.devices.iter().filter(is_strip).filter(is_here).filter(|d| !fed.contains(&d.id)).count()
}

/// What a list of cords or parts says of them.
pub fn strip_cords_words(strips: usize) -> Option<String> {
    match strips {
        0 => None,
        1 => Some(
            "1 power strip needs a cord of its own, into a UPS or the wall. It is not drawn, and not counted here."
                .to_owned(),
        ),
        n => Some(format!(
            "{n} power strips need a cord of their own, into a UPS or the wall. They are not drawn, and not counted here."
        )),
    }
}

/// Links that somebody drew, that stand for a cable, and that have none.
fn uncabled(document: &Document, covered: impl Fn(&Device) -> bool) -> usize {
    let found = compare_with_diagram(document);
    let with = found.cabled.iter().chain(&found.moved).chain(&found.elsewhere).map(|(link, _)| link);
    // One beside the link of a cable is a second line for that cable, and no cable to buy.
    let cabled: HashSet<&Id> = with.chain(found.left_over.iter().map(|(link, _)| link)).collect();
    let is_here = |id: &Id| document.devices.get(id.as_str()).is_some_and(&covered);
    let all = document.links.iter().filter(|l| is_a_cable(l));
    all.filter(|l| !cabled.contains(&l.id) && (is_here(&l.source_id) || is_here(&l.target_id))).count()
}

/// How many things stand outside a scope, and how many links in it have no cable behind them.
fn left_over(document: &Document, scope: Scope) -> (usize, usize) {
    let outside = document.devices.iter().filter(|d| ordering::is_a_part(d) && !scope.has(document, d));
    (outside.count(), uncabled(document, |device| scope.has(document, device)))
}

/// The same for a list that is made in another way, with what is not counted in words.
pub(crate) fn outside(document: &Document, scope: Scope) -> (usize, Vec<String>) {
    let (elsewhere, uncabled) = left_over(document, scope);
    (elsewhere, not_counted(uncabled, strips_without_cord(document, scope)))
}

/// What to buy: the gear in a rack, or every device in the project, since gear
/// that has no place yet still has to be bought.
pub fn bill_of_materials(document: &Document, scope: Scope, unit: LengthUnit) -> Materials {
    let mut lines: BTreeMap<(&str, String, &str, &str), MaterialRow> = BTreeMap::new();
    let mut out = Materials::default();
    let covered = |d: &&Device| scope.has(document, d);
    let parts = || document.devices.iter().filter(|d| ordering::is_a_part(d));
    (out.elsewhere, out.uncabled) = left_over(document, scope);
    out.loose_strips = strips_without_cord(document, scope);
    for device in parts().filter(covered) {
        let vendor = device.vendor.as_deref().unwrap_or_default().trim();
        let model = device.model.as_deref().unwrap_or_default().trim();
        let (watts, weight_kg) = (figure(device.watts), figure(device.weight_kg));
        let price = device.price_usd.filter(|p| *p == 0.).or_else(|| positive(device.price_usd));
        let (kind, known_as) = (ordering::kind(device), ordering::name(device));
        // A make and a model say which it is. Without them it is told apart by all that is known.
        let what = if model.is_empty() { &known_as } else { &kind };
        let key = (device.device_type.as_str(), what.clone(), vendor, model);
        let line = lines.entry(key).or_insert_with(|| MaterialRow {
            kind,
            known_as,
            quantity: 0,
            vendor: vendor.to_owned(),
            model: model.to_owned(),
            device_type: device.device_type.clone(),
            watts: 0.,
            weight_kg: 0.,
            price_usd: Some(0.),
        });
        line.quantity += 1;
        line.watts += watts;
        line.weight_kg += weight_kg;
        line.price_usd = line.price_usd.zip(price).map(|(sum, price)| sum + price);
        out.quantity += 1;
        out.watts += watts;
        out.weight_kg += weight_kg;
        out.price_usd += price.unwrap_or(0.);
        out.priced += usize::from(price.is_some());
    }
    out.rows = lines.into_values().collect();
    let mut racks: BTreeMap<String, usize> = BTreeMap::new();
    for rack in document.racks.iter().filter(|r| scope.covers(document, &r.id)) {
        *racks.entry(ordering::rack_name(rack)).or_default() += 1;
    }
    out.racks = racks.into_iter().collect();
    let small = small_parts(document, |device| covered(&device));
    (out.modules, out.cables) = (small.modules.into_iter().collect(), small.cables);
    out.cables.extend(planned_cords(document, scope, unit));
    out
}

#[cfg(test)]
mod tests {
    use nexmap_model::{DeviceType::*, Link, Location, LocationKind, PowerFeed, Rack};

    use super::*;
    use crate::testing::*;

    fn unit(id: &str, rack: &str, ru: i32) -> Device {
        Device { rack_id: Some(rack.into()), ..with_ports(racked(id, Switch, ru, 1), 3) }
    }

    #[test]
    fn a_rack_list_has_its_own_end_first_and_names_the_far_rack() {
        let mut tall = unit("b", "r2", 5);
        tall.ru_span = Some(2);
        let cables = [
            cable("local", ("a", "a-0"), ("c", "c-0")),
            cable("cross", ("a", "a-1"), ("b", "b-1")),
            cable("other", ("b", "b-0"), ("d", "d-0")),
        ];
        let doc = document(
            [rack("r1", 42), rack("r2", 42)],
            [unit("a", "r1", 1), tall, unit("c", "r1", 2), unit("d", "r2", 9)],
            cables,
        );
        let rows = cable_rows(&doc, Scope::Rack("r2"), LengthUnit::Feet);
        assert_eq!(rows.len(), 2);
        let cross = &rows[0];
        assert_eq!(
            (cross.from.as_str(), cross.from_units.as_str(), cross.to.as_str()),
            ("b:b-1", "U5–U6", "a:a-1")
        );
        assert_eq!((cross.cross_rack.as_str(), cross.to_rack.as_str()), ("to r1", "r1"));
        let all = cable_rows(&doc, Scope::All, LengthUnit::Feet);
        assert_eq!(all.len(), 3);
        assert_eq!((all[0].cross_rack.as_str(), all[1].cross_rack.as_str()), ("", "r1 → r2"));
        assert_eq!((all[0].length.as_str(), all[0].from_path.as_str()), ("5", ""));
    }

    #[test]
    fn vlans_are_shown_once_when_the_ends_agree() {
        let vlan = |a: Option<u16>, b: Option<u16>| {
            let with = |id: &str, vlan| {
                let mut d = unit(id, "r1", 1);
                d.interfaces[0].vlan = vlan;
                d
            };
            let doc = document(
                [rack("r1", 9)],
                [with("a", a), with("b", b)],
                [cable("c", ("a", "a-0"), ("b", "b-0"))],
            );
            cable_rows(&doc, Scope::All, LengthUnit::Feet)[0].vlan.clone()
        };
        assert_eq!(vlan(Some(10), Some(10)), "10");
        assert_eq!(vlan(Some(10), Some(20)), "10/20");
        assert_eq!(vlan(None, Some(20)), "20");
        assert_eq!(vlan(None, None), "");
    }

    #[test]
    fn a_path_leads_from_the_site_to_the_device_and_survives_a_ring_of_places() {
        let place = |id: &str, code: Option<&str>, parent: Option<&str>| Location {
            id: id.into(),
            code: code.map(Into::into),
            parent_id: parent.map(Into::into),
            ..Location::new(id, LocationKind::Site)
        };
        let mut doc =
            document([Rack { location_id: Some("room".into()), ..rack("r1", 9) }], [unit("a", "r1", 1)], []);
        doc.locations.extend([place("hq", Some("HQ"), None), place("room", None, Some("hq"))]);
        let path = |doc: &Document| device_path(doc, doc.devices.get("a").unwrap()).unwrap();
        assert_eq!(path(&doc), "HQ/room/r1/a");
        doc.locations.update("hq", |l| l.parent_id = Some("room".into()));
        assert_eq!(path(&doc), "HQ/room/r1/a");
    }

    #[test]
    fn power_lists_show_every_cord_and_source() {
        let server =
            Device { watts: Some(1700.), power_feed: Some(PowerFeed::Both), ..racked("esxi", Server, 12, 1) };
        let pb =
            Device { rated_amps: Some(10.), rated_volts: Some(200.), ..strip("pb", PowerFeed::B, 12, 12) };
        let doc =
            document([rack("r1", 12), rack("r2", 12)], [pb, strip("pa", PowerFeed::A, 12, 12), server], []);
        let cords = power_cord_rows(&doc, Scope::All);
        assert!(cords.iter().all(|c| c.cord == if c.outlet.is_empty() { "" } else { "planned" }));
        assert_eq!(cords.len(), 2);
        assert_eq!(
            (cords[0].units.as_str(), cords[0].strip.as_str(), cords[0].outlet.as_str()),
            ("U12", "pa", "C13-1")
        );
        let sources = power_source_rows(&doc, Scope::Rack("r1"));
        assert_eq!(
            (sources[0].source.as_str(), sources[0].status.as_str(), sources[0].rating.as_str()),
            ("pa", "no rating", "")
        );
        assert_eq!(
            sources[1],
            PowerSourceRow {
                rack: "r1".into(),
                source: "pb".into(),
                feed: "B".into(),
                rating: "10 A × 200 V · 2.00 kW".into(),
                load: "0.85 kW · 43%".into(),
                failover: "1.70 kW · 85%".into(),
                status: "past 80% if A fails".into(),
            }
        );
        assert!(power_source_rows(&doc, Scope::Rack("r2")).is_empty());
    }

    /// The cords of what gives power are cords too, each called the same whichever end was drawn
    /// first, and none of these is a UPS but the UPS.
    #[test]
    fn strips_and_switches_are_called_what_they_are_and_have_cords() {
        use crate::{catalogue::gear, placement::mount_new};
        let mut doc = document(
            [rack("r1", 20)],
            [strip("pa", PowerFeed::A, 8, 12), strip("pb", PowerFeed::B, 8, 13)],
            [],
        );
        let mut add = |key: &str, ru| {
            let made = gear(key).unwrap();
            mount_new(&mut doc, made, "r1", &made.slot(ru, 1)).unwrap()
        };
        let (switch, server, ups) = (add("transfer", 8), add("server-1u", 3), add("ups-1u", 1));
        let get = |id: &Id| doc.devices.get(id.as_str()).unwrap();
        let end = |id: &Id, port: &nexmap_model::Interface| PortRef {
            device_id: id.clone(),
            iface_id: port.id.clone(),
        };
        let inlet = |id: &Id| {
            let supplies = crate::parts::supplies_of(get(id));
            end(id, get(id).ports_of(&supplies[0].part.id).next().unwrap())
        };
        let outlets: Vec<PortRef> = get(&switch)
            .interfaces
            .iter()
            .filter(|p| crate::power::is_outlet(get(&switch), p))
            .map(|p| end(&switch, p))
            .collect();
        let cords = [(inlet(&server), outlets[0].clone()), (outlets[1].clone(), inlet(&ups))];
        for (a, b) in cords {
            crate::cabling::connect(&mut doc, a, b, "#2563eb", LengthUnit::Metres).unwrap();
        }
        let kinds: Vec<String> =
            cable_rows(&doc, Scope::All, LengthUnit::Metres).into_iter().map(|r| r.kind).collect();
        assert_eq!(kinds, ["Power cord, C14 to C13"; 2]);
        let name = |id: &Id| doc.devices.get(id.as_str()).unwrap().name.clone();
        let rows = power_cord_rows(&doc, Scope::All);
        let of = |id: &Id| {
            rows.iter()
                .filter(|r| r.device == name(id))
                .map(|r| (r.strip.clone(), r.cord))
                .collect::<Vec<_>>()
        };
        assert_eq!(of(&server), [(name(&switch), "drawn"), ("pb".to_owned(), "planned")]);
        assert_eq!(of(&ups), [(name(&switch), "drawn")]);
        assert_eq!(of(&switch), [("pa".to_owned(), "planned"), ("pb".to_owned(), "planned")]);
        // Each in an outlet that it can have, and that is what the cable tool takes.
        let mut taken: Vec<(&str, &str)> = rows.iter().map(|r| (&*r.strip, &*r.outlet)).collect();
        assert!(taken.iter().all(|(_, outlet)| !outlet.is_empty()), "{taken:?}");
        taken.sort_unstable();
        taken.dedup();
        assert_eq!(taken.len(), rows.len(), "no outlet twice");
        let list = bill_of_materials(&doc, Scope::All, LengthUnit::Metres);
        let mut kinds: Vec<(&str, usize)> = list.rows.iter().map(|r| (r.kind.as_str(), r.quantity)).collect();
        kinds.sort_unstable();
        assert_eq!(kinds, [("Power strip", 2), ("Server", 1), ("Transfer switch", 1), ("UPS", 1)]);
    }

    fn from_library(keys: &[&str]) -> Document {
        let mut doc = document([rack("r1", 42)], [], []);
        let mut ru = 1;
        for key in keys {
            let made = crate::catalogue::gear(key).unwrap();
            crate::placement::mount_new(&mut doc, made, "r1", &made.slot(ru, made.span)).unwrap();
            ru += made.span;
        }
        doc
    }

    /// Whoever orders from the list has to know which switch and which panel it is.
    #[test]
    fn every_line_has_a_name_that_can_be_ordered() {
        let keys = ["sw-48-up", "sw-24", "cable-mgr", "cable-mgr", "cable-mgr-2u", "blank", "server-2u"];
        let mut doc = from_library(&keys);
        let wall = |n: usize| Device {
            name: format!("Outlet {n:02}"),
            look: Some("wall".into()),
            ..device(&format!("o{n}"), Generic)
        };
        doc.devices.extend([wall(1), wall(2)]);
        doc.devices.extend([device("isp", Isp), device("vm", Vm)]);
        // Ports of its own make it no unit of the library any more.
        doc.devices.insert(with_ports(racked("own", Switch, 30, 1), 5));
        doc.devices
            .insert(Device { vendor: Some("Cisco".into()), ..with_ports(racked("c", Switch, 31, 1), 5) });
        let list = bill_of_materials(&doc, Scope::All, LengthUnit::Metres);
        let mut lines: Vec<(usize, String)> = list.rows.iter().map(|r| (r.quantity, r.name())).collect();
        lines.sort_by(|a, b| a.1.cmp(&b.1));
        let want = [
            (1, "24-port switch"),
            (1, "48-port PoE switch, 4 uplinks"),
            (1, "Blanking panel (1U)"),
            (2, "Cable manager (1U)"),
            (1, "Cable manager (2U)"),
            (1, "Cisco Switch, 5 ports, 1U"),
            (2, "Outlet"),
            (1, "Server (2U)"),
            (1, "Switch, 5 ports, 1U"),
        ];
        assert_eq!(lines, want.map(|(n, name)| (n, name.to_owned())));
        assert_eq!(list.quantity, 11, "the provider and what runs on a machine are no parts");
    }

    /// A unit is known again by its shape, and one that could be two is called by what is certain.
    #[test]
    fn the_whole_library_has_its_own_names() {
        for gear in crate::catalogue::GEAR.iter() {
            let mut unit = gear.device("x", "l".into());
            (unit.rack_id, unit.ru) = (Some("r1".into()), Some(1));
            let name = crate::ordering::name(&unit);
            assert!(!name.contains("Node") && name != "Switch" && name != "Server", "{}: {name}", gear.key);
            assert!(name.starts_with(gear.label) || name.contains(crate::ordering::kind(&unit).as_str()));
        }
    }

    /// The cords that the plan counts on have to be bought as well. Once one is drawn it is in
    /// the other line, and never in both.
    #[test]
    fn cords_that_nobody_has_drawn_are_lines_of_their_own() {
        let mut doc = from_library(&["pdu-1u", "server-1u", "server-1u"]);
        let count = |doc: &Document, scope| {
            let list = bill_of_materials(doc, scope, LengthUnit::Metres);
            let sum = |planned: bool| {
                let own = list.cables.iter().filter(|c| c.planned == planned && c.family == Family::Power);
                own.map(|c| c.count).sum::<usize>()
            };
            (sum(false), sum(true))
        };
        let rows = power_cord_rows(&doc, Scope::All);
        let all = rows.len();
        assert!(all >= 2 && rows.iter().all(|r| r.cord != "drawn"), "{rows:?}");
        assert_eq!(count(&doc, Scope::All), (0, all));
        assert_eq!(count(&doc, Scope::Rack("r1")), (0, all));
        let strip = doc.devices.iter().find(|d| is_pdu(d)).unwrap();
        let server = doc.devices.iter().find(|d| d.device_type == Server).unwrap();
        let inlet = server.ports_of(&crate::parts::supplies_of(server)[0].part.id).next().unwrap();
        let outlet = strip.interfaces.iter().find(|p| p.name == rows[0].outlet).unwrap();
        let end = |d: &Device, p: &nexmap_model::Interface| PortRef {
            device_id: d.id.clone(),
            iface_id: p.id.clone(),
        };
        let (a, b) = (end(server, inlet), end(strip, outlet));
        let before = bill_of_materials(&doc, Scope::All, LengthUnit::Metres).cables;
        let id = crate::cabling::connect(&mut doc, a, b, "#000", LengthUnit::Metres).unwrap();
        assert_eq!(count(&doc, Scope::All), (1, all - 1));
        // It stays the same cord, with the same length.
        let list = bill_of_materials(&doc, Scope::All, LengthUnit::Metres).cables;
        let drawn = list.iter().find(|c| !c.planned).unwrap();
        assert!(
            before.iter().any(|c| (&c.name, c.length_ft) == (&drawn.name, drawn.length_ft)),
            "{before:?}"
        );
        assert_eq!(
            power_cord_rows(&doc, Scope::All).iter().filter(|r| r.cable == Some(id.clone())).count(),
            1
        );
    }

    #[test]
    fn a_list_says_what_is_not_in_it() {
        let mut doc = from_library(&["sw-24"]);
        doc.devices.extend([device("ap", AccessPoint), device("cam", Camera)]);
        let switch = doc.devices.iter().find(|d| d.device_type == Switch).unwrap().id.clone();
        doc.links.extend([link("1", switch.as_str(), "ap"), link("2", switch.as_str(), "cam")]);
        doc.links.insert(Link { link_type: Some("Wi-Fi".into()), ..link("3", "ap", "cam") });
        let one = bill_of_materials(&doc, Scope::Rack("r1"), LengthUnit::Metres);
        assert_eq!((one.quantity, one.elsewhere, one.uncabled), (1, 2, 2));
        assert_eq!(
            one.left_out(Scope::Rack("r1")),
            [
                "2 things outside this rack are not in this list.",
                "2 links on the diagram have no cable yet, and are not counted."
            ]
        );
        doc.racks.remove("r1");
        let all = bill_of_materials(&doc, Scope::All, LengthUnit::Metres);
        assert_eq!((all.quantity, all.elsewhere, all.uncabled), (3, 0, 2), "also without a rack");
    }

    /// Whoever orders by the list would come to the site one cord short.
    #[test]
    fn a_list_says_that_the_cords_of_the_strips_are_not_in_it() {
        let mut doc = from_library(&["sw-24", "pdu", "pdu"]);
        let all = |doc: &Document| bill_of_materials(doc, Scope::All, LengthUnit::Metres);
        assert_eq!(
            all(&doc).not_counted(),
            [
                "2 power strips need a cord of their own, into a UPS or the wall. They are not drawn, and not counted here."
            ]
        );
        // One of them is drawn into a UPS.
        let strip = doc.devices.iter().find(|d| is_pdu(d)).unwrap().clone();
        let inlet = strip.interfaces.iter().find(|p| !is_outlet(&strip, p));
        let inlet = match inlet {
            Some(inlet) => inlet.id.clone(),
            None => {
                let port = nexmap_model::Interface {
                    kind: Some("C14 inlet".into()),
                    ..nexmap_model::Interface::new("Power in")
                };
                let id = port.id.clone();
                doc.devices.update(strip.id.as_str(), |d| d.interfaces.push(port));
                id
            }
        };
        let ups = nexmap_model::PortRef { device_id: "wall".into(), iface_id: "x".into() };
        let end = nexmap_model::PortRef { device_id: strip.id, iface_id: inlet };
        doc.rack_cables.insert(RackCable::new(end, ups, "#000000"));
        assert_eq!(strips_without_cord(&doc, Scope::All), 1);
        assert_eq!(strips_without_cord(&doc, Scope::Rack("another")), 0);
    }

    /// One that nobody gave a feed or a rating is a UPS all the same.
    #[test]
    fn every_ups_is_among_the_strips() {
        let mut doc = from_library(&["ups", "pdu-1u"]);
        let ups = doc.devices.iter().find(|d| is_rack_ups(d)).unwrap().id.clone();
        for (feed, watts, status) in [
            (None, Some(3000.), "no feed chosen"),
            (Some(PowerFeed::A), None, "no rating"),
            (Some(PowerFeed::Both), Some(3000.), "on both feeds"),
            (Some(PowerFeed::A), Some(3000.), "fine"),
        ] {
            doc.devices.update(ups.as_str(), |d| (d.power_feed, d.rated_watts) = (feed, watts));
            let rows = power_source_rows(&doc, Scope::All);
            assert_eq!(rows.len(), 2, "{rows:?}");
            assert_eq!(rows.last().unwrap().status, status);
        }
    }

    #[test]
    fn like_units_share_a_line_and_a_price_is_only_shown_when_whole() {
        let priced = |id: &str, model: &str, price| Device {
            model: Some(model.into()),
            price_usd: price,
            watts: Some(100.),
            ..racked(id, Server, 1, 1)
        };
        let loose = device("spare", Switch);
        let gear = [
            priced("a", "X", Some(10.)),
            priced("b", " X ", Some(20.)),
            priced("c", "Y", Some(5.)),
            priced("d", "Y", None),
            loose,
        ];
        let doc = document([rack("r1", 9)], gear, []);
        let all = bill_of_materials(&doc, Scope::All, LengthUnit::Metres);
        let lines: Vec<_> = all.rows.iter().map(|r| (r.name(), r.quantity, r.price_usd)).collect();
        assert_eq!(lines, [("X".into(), 2, Some(30.)), ("Y".into(), 2, None), ("Switch".into(), 1, None)]);
        assert_eq!((all.quantity, all.priced, all.price_usd, all.watts), (5, 3, 35., 400.));
        assert_eq!(bill_of_materials(&doc, Scope::Rack("r1"), LengthUnit::Metres).quantity, 4);
    }
}
