//! What the Sheet has to say, read from the design: the networks, the way in, what hangs on
//! which port, and what runs where. Nothing here is guessed. What nobody has written down is
//! not there, or is empty.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    net::IpAddr,
    sync::Arc,
};

use nexmap_art::{Look, Rgb};
use nexmap_engine::{
    iface::{is_virtual, normalize_speed},
    ip::{Cidr, CidrIndex, parse_host},
    topology::{carries_network, carries_power, display_name},
};
use nexmap_model::{
    Device, DeviceType, Document, HardwareKind, Id, Link, Location, MayReach, PortRef, ReachKind,
};
use nexmap_plan::{
    blast::StressTest,
    colour::{ColourBy, Tag, colour_view, vlan_colour},
};
use nexmap_rack::{gear::is_power_port, trace::Wiring};
use nexmap_running::{
    net::{Kind, Status},
    plan::{Ask, Design, Is, Key},
    scene::look_of,
};

use crate::{document::natural, names};

/// One network: a VLAN with its ranges, or a range that is in none.
#[derive(Clone, Debug, PartialEq)]
pub struct Net {
    /// Its name, and its number or range where it has none.
    pub name: String,
    /// "VLAN 10", or nothing.
    pub number: String,
    pub range: String,
    pub note: String,
    /// What it may reach, by name. `None` when nobody has said, and empty for nothing.
    pub may: Option<Vec<String>>,
    /// Who may reach it. `None` when that is not known of all the others.
    pub let_in: Option<Vec<String>>,
    /// The place of its colour among those of the app, or the colour somebody gave it.
    pub hue: usize,
    pub own: Option<Rgb>,
}

/// A port as it is drawn.
#[derive(Clone, Debug)]
pub struct Port {
    pub name: String,
    /// Networks that are written on the port itself.
    pub nets: Vec<usize>,
    /// It takes a module.
    pub cage: bool,
    /// The panel or wall socket its cable ends at, where nobody has written down what is behind that.
    pub open: Option<String>,
}

/// A connection of the network between two pieces of gear.
#[derive(Clone, Debug)]
pub struct Wire {
    /// The gear at both ends, and which of its ports.
    pub ends: [(usize, Option<usize>); 2],
    /// "2.5G", when it is written down or both ports say it.
    pub speed: Option<String>,
    pub nets: Vec<usize>,
    /// Over the air.
    pub air: bool,
    /// Feeds what is at its end.
    pub power: bool,
    /// Several of these are one.
    pub bond: bool,
    /// What it is called or what kind it is, where that says more than that it is a cable.
    pub words: String,
}

impl Wire {
    pub fn far(&self, from: usize) -> (usize, Option<usize>) {
        if self.ends[0].0 == from { self.ends[1] } else { self.ends[0] }
    }

    pub fn near(&self, from: usize) -> Option<usize> {
        if self.ends[0].0 == from { self.ends[0].1 } else { self.ends[1].1 }
    }
}

#[derive(Clone, Debug)]
pub struct Gear {
    pub id: Id,
    pub thing: Option<usize>,
    pub name: String,
    /// What it is, in somebody's words or ours.
    pub role: String,
    pub kind: DeviceType,
    pub look: Look,
    pub address: String,
    /// What it is called in the network.
    pub host: String,
    /// What is inside it: what that is, and which.
    pub inside: Vec<(String, String)>,
    /// What it keeps data on, by its id: the name, and how large and how safe it is.
    pub pools: Vec<(Id, String, String)>,
    /// The Wi-Fi networks it gives, and which network each leads to.
    pub wifi: Vec<(String, Option<usize>)>,
    /// Who made it, and which one it is.
    pub made: String,
    /// The first lines that somebody wrote about it.
    pub notes: Vec<String>,
    /// What to do when something goes wrong, whole and in the lines it was written in, from
    /// where the notes begin to say it. With how many of [`Self::notes`] stand before that.
    pub help: Option<(usize, String)>,
    /// Where it stands, by its number in [`Facts::places`].
    pub place: usize,
    pub nets: Vec<usize>,
    pub ports: Vec<Port>,
    pub wires: Vec<usize>,
    /// What it hangs on: that piece of gear, and all the wires to it.
    pub up: Option<(usize, Vec<usize>)>,
    /// What hangs on it, in the order of its ports.
    pub down: Vec<usize>,
    /// How many services run on it, however deep.
    pub services: usize,
}

/// Whether a note says what to do, and not only what something is.
fn is_help(note: &str) -> bool {
    const WORDS: &[&str] = &[
        "call",
        "ring",
        "phone",
        "unplug",
        "restart",
        "reboot",
        "gone",
        "if",
        "when",
        "help",
        "support",
        "contact",
        "ask",
        "then",
        "hotline",
        "emergency",
        "first",
    ];
    let words: Vec<String> =
        note.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
    // A telephone number is there to be called: "Marie, 0800 000 111".
    let digits = |n: &str| n.chars().filter(char::is_ascii_digit).count();
    let number =
        note.split(|c: char| !c.is_ascii_digit() && !" +-/()".contains(c)).any(|part| digits(part) >= 7);
    number || words.len() > 2 && words.iter().filter(|w| WORDS.contains(&w.as_str())).count() > 0
}

impl Gear {
    /// Passes the network on.
    pub fn is_net(&self) -> bool {
        use DeviceType::*;
        matches!(
            self.kind,
            Router
                | Switch
                | Firewall
                | SdwanEdge
                | CellularRouter
                | Olt
                | Dslam
                | LoadBalancer
                | WebFirewall
                | IntrusionDetection
                | PoeInjector
                | VpnGateway
        )
    }

    /// Has so much in it that it gets a frame of its own.
    pub fn is_big(&self) -> bool {
        (self.services >= 3 || !self.pools.is_empty()) && !self.is_net()
    }
}

/// One way in from outside.
#[derive(Clone, Debug)]
pub struct Way {
    /// The line, and what stands between it and the first gear of one's own.
    pub chain: Vec<usize>,
    /// The first gear that passes the network on.
    pub edges: Vec<usize>,
    /// How fast it is each way, where the two differ.
    pub speed: String,
}

/// What belongs together when a design is told a part at a time: what stands in a place, or where
/// there are hardly any places, what hangs on one host.
#[derive(Clone, Debug)]
pub struct Part {
    pub name: String,
    pub gear: Vec<usize>,
    /// A place or one thing, and not several.
    pub is_one: bool,
    /// The one thing that it is called by, with what hangs on it.
    pub head: Option<usize>,
    /// The rack that all of it is in, and how many units high that is.
    pub rack: Option<(Id, i32)>,
}

const REST: &str = "Everything else";

/// What goes at once when more than one thing fails.
#[derive(Clone, Debug)]
pub struct Together {
    pub name: String,
    /// Whatever fails, by its place among the things.
    pub things: Vec<usize>,
    /// What it is about, where no service stops.
    pub fine: String,
    /// The same where some do.
    pub bad: String,
    /// Devices that go dark with it.
    pub dark: usize,
    /// Whether the design leaves open what else stops, which both sentences then say.
    pub is_open: bool,
    /// Of how many things that is said.
    pub open: usize,
}

/// A battery, and what is on it.
#[derive(Clone, Debug)]
pub struct Battery {
    pub gear: usize,
    /// What is plugged into it, and into which outlet where that is written down.
    pub feeds: Vec<(usize, String)>,
    /// How many minutes it lasts, when anything says what it carries.
    pub minutes: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct Facts {
    pub design: Arc<Design>,
    /// How many devices there are, counted as everywhere else.
    pub devices: usize,
    pub nets: Vec<Net>,
    pub places: Vec<String>,
    /// For each place the one it is in at the top, such as a site.
    pub sites: Vec<String>,
    /// What those are called: a site or a place.
    pub site_word: &'static str,
    pub gear: Vec<Gear>,
    pub wires: Vec<Wire>,
    pub ways: Vec<Way>,
    pub batteries: Vec<Battery>,
    pub parts: Vec<Part>,
    /// Pairs of which one stands in for the other, and the feeds.
    pub pairs: Vec<Together>,
    pub feeds: Vec<Together>,
    /// What passes the network on and has something on it, each before what hangs on it.
    pub bands: Vec<usize>,
    /// Not joined to anything that passes the network on.
    pub loose: Vec<usize>,
    /// That links name other ports than their cables are in.
    pub unsettled: Option<String>,
    /// Which network an address is in.
    index: Vec<(Cidr, usize)>,
    by_id: HashMap<Id, usize>,
}

fn lower(text: &str) -> String {
    // Not "nAS": only a word in small letters loses its capital.
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(a), Some(b)) if b.is_lowercase() => a.to_lowercase().chain([b]).chain(chars).collect(),
        _ => text.to_owned(),
    }
}

fn role(device: &Device) -> String {
    let own = names::short(device.role.as_deref().unwrap_or_default(), 60);
    if !own.trim().is_empty() {
        return own;
    }
    many(&kind_of(device), 1).trim_start_matches("1 ").to_owned()
}

/// The kind of a device. Files keep a power strip and a transfer switch as a UPS.
fn kind_of(device: &Device) -> DeviceType {
    use nexmap_rack::gear::{is_pdu, is_transfer_switch};
    match device {
        d if is_transfer_switch(d) => DeviceType::Other(SWITCH.into()),
        d if is_pdu(d) => DeviceType::Other(STRIP.into()),
        d => nexmap_running::net::sort_of(d),
    }
}

const STRIP: &str = "power strip";
const SWITCH: &str = "transfer switch";

/// What a kind is called when there are several.
pub fn many(kind: &DeviceType, count: usize) -> String {
    use DeviceType::*;
    let (one, more) = match kind {
        Router => ("router", "routers"),
        Switch => ("switch", "switches"),
        Firewall => ("firewall", "firewalls"),
        AccessPoint => ("access point", "access points"),
        Server => ("server", "servers"),
        Storage => ("storage", "storage"),
        EndUser => ("computer", "computers"),
        Laptop => ("laptop", "laptops"),
        Printer => ("printer", "printers"),
        Camera => ("camera", "cameras"),
        IpPhone => ("telephone", "telephones"),
        Mobile => ("phone", "phones"),
        Nas => ("NAS", "NAS"),
        Ups => ("UPS", "UPS"),
        Tv => ("television", "televisions"),
        Iot => ("smart device", "smart devices"),
        Sensor => ("sensor", "sensors"),
        Vm => ("virtual machine", "virtual machines"),
        PointOfSale => ("till", "tills"),
        VideoRecorder => ("recorder", "recorders"),
        kind if *kind == nexmap_running::net::card_terminal() => ("card terminal", "card terminals"),
        Other(own) if own.as_ref() == STRIP => (STRIP, "power strips"),
        Other(own) if own.as_ref() == SWITCH => (SWITCH, "transfer switches"),
        Generic | Other(_) => ("device", "devices"),
        _ => {
            let kind = nexmap_art::Device::from_slug(kind.as_str()).map_or(kind.label(), |k| k.label());
            let name = lower(kind);
            let ends = name.ends_with('s') || name.ends_with('x') || name.ends_with("ch");
            let many = if ends { format!("{name}es") } else { format!("{name}s") };
            return format!("{count} {}", if count == 1 { name } else { many });
        }
    };
    format!("{count} {}", if count == 1 { one } else { more })
}

/// How fast in megabits, for the width of a line.
pub fn megabits(speed: &str) -> f64 {
    let (number, unit) = speed.split_at(speed.len().saturating_sub(1));
    let number: f64 = number.parse().unwrap_or(0.);
    if unit == "G" { number * 1000. } else { number }
}

/// Passes the line on to the first gear of one's own, and does nothing else.
fn is_between(kind: &DeviceType) -> bool {
    matches!(kind, DeviceType::Modem | DeviceType::Ont | DeviceType::MediaConverter)
}

fn is_air(text: Option<&str>) -> bool {
    text.is_some_and(|t| {
        let t = t.to_lowercase();
        ["wi-fi", "wifi", "wireless", "802.11", "wlan"].iter().any(|w| t.contains(w))
    })
}

struct Nets {
    all: Vec<Net>,
    /// By the number of their VLAN.
    by_vlan: HashMap<u16, usize>,
    index: Vec<(Cidr, usize)>,
}

fn nets(document: &Document) -> Nets {
    let mut all: Vec<Net> = Vec::new();
    let mut by_vlan = HashMap::new();
    let mut by_id: HashMap<Id, usize> = HashMap::new();
    let mut rules: Vec<(usize, Option<&Vec<MayReach>>)> = Vec::new();
    let first = |text: Option<&str>| {
        names::short(text.unwrap_or_default().lines().next().unwrap_or_default().trim(), 160)
    };
    let mut vlans: Vec<_> = document.vlans.iter().collect();
    vlans.sort_by_key(|v| v.vlan_id);
    for vlan in vlans {
        let Ok(number) = u16::try_from(vlan.vlan_id) else { continue };
        let (hue, own) = vlan_colour(document, number);
        let name = names::short(vlan.name.trim(), 60);
        by_vlan.entry(number).or_insert(all.len());
        all.push(Net {
            number: format!("VLAN {number}"),
            name: if name.is_empty() { format!("VLAN {number}") } else { name },
            range: String::new(),
            note: first(vlan.notes.as_deref()),
            may: None,
            let_in: None,
            hue,
            own,
        });
        by_id.insert(vlan.id.clone(), all.len() - 1);
        rules.push((all.len() - 1, vlan.may_reach.as_ref()));
    }
    let mut index = Vec::new();
    for subnet in document.subnets.iter() {
        let range = names::short(subnet.cidr.trim(), 60);
        let vlan = subnet.vlan_id.and_then(|v| by_vlan.get(&u16::try_from(v).ok()?).copied());
        let at = match vlan.and_then(|i| Some((i, all.get_mut(i)?))) {
            Some((i, net)) => {
                if !net.range.is_empty() {
                    net.range += ", ";
                }
                net.range += &range;
                if net.note.is_empty() {
                    net.note = first(subnet.notes.as_deref());
                }
                i
            }
            None => {
                let name = names::short(subnet.name.as_deref().unwrap_or_default().trim(), 60);
                let number = subnet.vlan_id.map(|v| format!("VLAN {v}")).unwrap_or_default();
                all.push(Net {
                    name: if name.is_empty() { range.clone() } else { name },
                    number,
                    range: range.clone(),
                    note: first(subnet.notes.as_deref()),
                    may: None,
                    let_in: None,
                    hue: all.len(),
                    own: None,
                });
                all.len() - 1
            }
        };
        by_id.insert(subnet.id.clone(), at);
        rules.push((at, subnet.may_reach.as_ref()));
        if let Some(cidr) = Cidr::parse(&subnet.cidr) {
            index.push((cidr, at));
        }
    }
    who_reaches_whom(&mut all, &by_id, &rules);
    Nets { all, by_vlan, index }
}

type Rules<'a> = [(usize, Option<&'a Vec<MayReach>>)];

/// Says for each network what it may reach, and from that who may reach it.
fn who_reaches_whom(all: &mut [Net], by_id: &HashMap<Id, usize>, rules: &Rules) {
    if rules.iter().all(|r| r.1.is_none()) {
        return;
    }
    let mut reached: Vec<Vec<String>> = vec![Vec::new(); all.len()];
    for (from, said) in rules {
        let Some(said) = said else { continue };
        let mut out: Vec<String> = Vec::new();
        let mut outside = Vec::new();
        for own in said.iter() {
            let only =
                own.only.as_deref().map(str::trim).filter(|t| !t.is_empty()).map(|t| names::short(t, 60));
            if own.kind == ReachKind::Internet {
                outside.push(only.map_or("Internet".to_owned(), |o| format!("Internet ({o})")));
                continue;
            }
            let Some(to) = own.to_id.as_ref().and_then(|id| by_id.get(id)).copied() else { continue };
            if to == *from {
                continue;
            }
            let name = all[to].name.clone();
            out.push(only.as_ref().map_or(name.clone(), |o| format!("{name} ({o})")));
            let who = all[*from].name.clone();
            let who = only.map_or(who.clone(), |o| format!("{who} ({o})"));
            if !reached[to].contains(&who) {
                reached[to].push(who);
            }
        }
        out.append(&mut outside);
        all[*from].may.get_or_insert_default().extend(out);
    }
    // Who is let in is known when all the others have said where they go.
    let said: Vec<bool> = all.iter().map(|n| n.may.is_some()).collect();
    for (i, net) in all.iter_mut().enumerate() {
        let known = said.iter().enumerate().all(|(k, s)| k == i || *s);
        let own = std::mem::take(&mut reached[i]);
        net.let_in = (known || !own.is_empty()).then_some(own);
    }
}

impl Facts {
    pub fn read(document: &Document) -> Self {
        Self::of(document, Arc::new(Design::new(document)))
    }

    /// The same, where the design has been worked out already.
    pub fn of(document: &Document, design: Arc<Design>) -> Self {
        let Nets { all: nets, by_vlan, index } = nets(document);
        let ranges: CidrIndex<usize> = index.iter().copied().collect();
        let in_range = |text: &str| -> Option<usize> { Some(*ranges.best(parse_host(text)?)?.1) };
        let view = colour_view(document, ColourBy::Vlan, None);
        let tagged = |tag: Option<&Arc<Tag>>| -> Vec<usize> {
            let marks = tag.into_iter().flat_map(|t| &t.marks);
            let number = |key: &str| key.strip_prefix("vlan:")?.parse::<u16>().ok();
            marks.filter_map(|m| by_vlan.get(&number(&m.key)?).copied()).collect()
        };

        let mut places: Vec<String> = Vec::new();
        let mut sites: Vec<String> = Vec::new();
        let mut known: HashMap<Id, usize> = HashMap::new();
        let mut place_of = |device: &Device| -> usize {
            let rack = device.rack_id.as_ref().and_then(|id| document.racks.get(id.as_str()));
            // Where it stands on a floor plan counts first, as in the Plan.
            let id = design.stands_in(&device.id).or(device.location_id.as_ref());
            let id = id.or(rack.and_then(|r| r.location_id.as_ref()));
            let place = id.and_then(|id| document.locations.get(id.as_str()));
            if let Some(place) = place {
                if let Some(at) = known.get(&place.id) {
                    return *at;
                }
                let way = way_up(document, place);
                let site = way.last().map(|l| names::short(l.name.trim(), 60)).unwrap_or_default();
                let words: Vec<String> = way
                    .iter()
                    .rev()
                    .map(|l| names::short(l.name.trim(), 40))
                    .filter(|n| !n.is_empty())
                    .collect();
                places.push(words.join(", "));
                sites.push(site);
                known.insert(place.id.clone(), places.len() - 1);
                return places.len() - 1;
            }
            let written = [device.location.as_deref(), rack.and_then(|r| r.site.as_deref())];
            let text =
                written.into_iter().flatten().map(str::trim).find(|t| !t.is_empty()).unwrap_or_default();
            let text = names::short(text, 60);
            match places.iter().position(|p| *p == text) {
                Some(at) => at,
                None => {
                    // "Head Office, First, Closet" is at the site "Head Office".
                    sites.push(text.split(',').next().unwrap_or_default().trim().to_owned());
                    places.push(text);
                    places.len() - 1
                }
            }
        };

        let mut gear: Vec<Gear> = Vec::new();
        let mut by_id: HashMap<Id, usize> = HashMap::new();
        let mut port_at: HashMap<(usize, &str), usize> = HashMap::new();
        // Ports that only the links name, as a list of cables does. They are ports all the same.
        let mut named: HashMap<&Id, Vec<&str>> = HashMap::new();
        for link in document.links.iter().filter(|l| carries_network(l)) {
            for (device, port, name) in ends_in_words(link) {
                if let (None, Some(name)) = (port, name) {
                    named.entry(device).or_default().push(name);
                }
            }
        }
        let mut name_at: HashMap<(usize, String), usize> = HashMap::new();
        for device in document.devices.iter() {
            let thing = design.at(&Key::Device(device.id.clone()));
            if thing.is_none() || nexmap_rack::gear::passes_through(&device.device_type) {
                continue;
            }
            let at = gear.len();
            by_id.insert(device.id.clone(), at);
            let mut ports = Vec::new();
            for port in device.interfaces.iter() {
                if is_power_port(device, port) || is_virtual(&port.name) || no_socket(port) {
                    continue;
                }
                port_at.insert((at, port.id.as_str()), ports.len());
                let connector = nexmap_engine::fit::connector(device, port);
                use nexmap_engine::fit::Connector;
                ports.push(Port {
                    name: names::short(port.name.trim(), 24),
                    nets: {
                        let numbers = port.vlan.into_iter().chain(port.tagged_vlans.iter().copied());
                        let mut all: Vec<usize> = numbers.filter_map(|v| by_vlan.get(&v).copied()).collect();
                        all.sort_unstable();
                        all.dedup();
                        all
                    },
                    cage: matches!(
                        connector,
                        Connector::Cage(_) | Connector::WideCage(_) | Connector::Fibre(_)
                    ),
                    open: None,
                });
            }
            for (i, port) in ports.iter().enumerate() {
                name_at.entry((at, port.name.to_lowercase())).or_insert(i);
            }
            let mut more = named.remove(&device.id).unwrap_or_default();
            more.sort_by(|a, b| natural(a, b));
            for name in more {
                let name = names::short(name, 24);
                let next = ports.len();
                if *name_at.entry((at, name.to_lowercase())).or_insert(next) == next {
                    ports.push(Port { name, nets: Vec::new(), cage: false, open: None });
                }
            }
            let mut own = tagged(view.devices.get(&device.id));
            let address = thing.map(|t| design.things[t].address.to_string()).unwrap_or_default();
            if own.is_empty() {
                own.extend(in_range(&address));
            }
            let made: Vec<&str> = [device.vendor.as_deref(), device.model.as_deref()]
                .into_iter()
                .flatten()
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .collect();
            let some = |text: &Option<String>| names::short(text.as_deref().unwrap_or_default().trim(), 100);
            let system = some(&device.system);
            // What has a field of its own is not said again from the notes.
            let host = some(&device.hostname);
            let notes = device.notes.as_deref().unwrap_or_default().lines().map(str::trim);
            let notes = notes.filter(|l| *l != host && *l != system);
            let written: Vec<&str> = notes.filter(|l| !l.is_empty()).collect();
            let before = usize::from(!system.is_empty());
            let help = written.iter().position(|l| is_help(l));
            let help = help.map(|at| (before + at, written[at..].join("\n")));
            let notes = std::iter::once(system.as_str()).chain(written);
            let inside = device
                .hardware
                .iter()
                .map(|h| (part_word(&h.kind).to_owned(), names::short(&h.words(), 120)));
            let pools = device.pools.iter().map(|p| {
                let more = [some(&p.layout), some(&p.size)];
                let more: Vec<String> = more.into_iter().filter(|t| !t.is_empty()).collect();
                (p.id.clone(), names::short(p.name.trim(), 60), more.join(", "))
            });
            let wifi = device.wifi.iter().map(|w| {
                let net = w.vlan.and_then(|v| by_vlan.get(&u16::try_from(v).ok()?).copied());
                (names::short(w.name.trim(), 60), net)
            });
            gear.push(Gear {
                thing,
                name: names::short(display_name(device), 80),
                // "NAS, a NAS" says nothing.
                role: {
                    let own = role(device);
                    let own = Some(own).filter(|r| !r.eq_ignore_ascii_case(display_name(device).trim()));
                    let dark = thing.filter(|t| design.is_dark(*t)).map(|_| "no power".to_owned());
                    dark.into_iter().chain(own).collect::<Vec<_>>().join(" \u{b7} ")
                },
                look: look_of(device),
                address: names::short(&address, 60),
                made: names::short(&made.join(" "), 80),
                inside: inside.filter(|h| !h.1.is_empty()).collect(),
                pools: pools.collect(),
                wifi: wifi.collect(),
                host: host.clone(),
                help,
                notes: notes.filter(|l| !l.is_empty()).take(2).map(|l| names::short(l, 120)).collect(),
                place: place_of(device),
                nets: own,
                ports,
                wires: Vec::new(),
                up: None,
                down: Vec::new(),
                services: 0,
                kind: kind_of(device),
                id: device.id.clone(),
            });
        }
        for thing in (0..design.things.len()).filter(|i| design.things[*i].is == Is::Service) {
            let machine = design.things[design.machine(thing)].key.device();
            if let Some(own) = machine.and_then(|id| by_id.get(id)).and_then(|i| gear.get_mut(*i)) {
                own.services += 1;
            }
        }

        let wires = wires(document, &gear, &by_id, &port_at, &name_at, &|id| tagged(view.links.get(id)));
        for ((at, port), end) in cabled_to(document, &by_id, &port_at) {
            gear[at].ports[port].open = Some(end);
        }
        for (i, wire) in wires.iter().enumerate() {
            for (at, _) in wire.ends {
                gear[at].wires.push(i);
            }
        }
        let mut facts = Self {
            design,
            devices: document.devices.len(),
            nets,
            places,
            sites,
            site_word: nexmap_plan::sites::word_for_places(document),
            gear,
            wires,
            ways: Vec::new(),
            batteries: Vec::new(),
            parts: Vec::new(),
            pairs: Vec::new(),
            feeds: Vec::new(),
            bands: Vec::new(),
            loose: Vec::new(),
            unsettled: nexmap_rack::trace::unsettled_links(document),
            index,
            by_id,
        };
        facts.one_site();
        facts.find_ways();
        for way in &mut facts.ways {
            let id = &facts.gear[way.chain[0]].id;
            let speeds = document.links.iter().filter(|l| l.touches(id));
            way.speed = speeds.map(speed_words).find(|t| !t.is_empty()).unwrap_or_default();
        }
        facts.hang();
        facts.find_batteries(document);
        facts.find_parts(document);
        facts.find_pairs();
        facts.find_feeds(document);
        facts
    }

    fn find_parts(&mut self, document: &Document) {
        let outside: HashSet<usize> = self.ways.iter().flat_map(|w| w.chain.iter().copied()).collect();
        let strip = |g: &Gear| matches!(g.thing.map(|t| self.design.things[t].is), Some(Is::Strip(_)));
        let own = |i: &usize| !outside.contains(i) && !strip(&self.gear[*i]);
        let mut by: Vec<Vec<usize>> = vec![Vec::new(); self.places.len()];
        for i in (0..self.gear.len()).filter(own) {
            by[self.gear[i].place].push(i);
        }
        let mut heads = false;
        let named = by.iter().enumerate().filter(|(p, all)| !all.is_empty() && !self.places[*p].is_empty());
        let mut parts: Vec<(String, Vec<usize>)> = Vec::new();
        if named.count() >= 3 {
            for (place, all) in by.into_iter().enumerate().filter(|(_, all)| !all.is_empty()) {
                let name = self.places[place].clone();
                parts.push((if name.is_empty() { "No place yet".into() } else { name }, all));
            }
        } else {
            // What hangs on each host, and each machine with much in it.
            heads = true;
            let bands: HashSet<usize> = self.bands.iter().copied().collect();
            let mut rest: Vec<usize> = Vec::new();
            for i in self.bands.iter().copied().chain((0..self.gear.len()).filter(own)) {
                let g = &self.gear[i];
                if bands.contains(&i) {
                    if parts.iter().any(|p| p.1[0] == i) {
                        continue;
                    }
                    let small =
                        g.down.iter().copied().filter(|d| !bands.contains(d) && !self.gear[*d].is_big());
                    parts.push((g.name.clone(), std::iter::once(i).chain(small).collect()));
                } else if g.is_big() {
                    parts.push((g.name.clone(), vec![i]));
                } else if g.up.is_none() {
                    rest.push(i);
                }
            }
            if !rest.is_empty() {
                parts.push((REST.into(), rest));
            }
        }
        self.parts = parts
            .into_iter()
            .map(|(name, gear)| {
                let rack_of = |g: &usize| document.devices.get(self.gear[*g].id.as_str())?.rack_id.clone();
                let first = rack_of(&gear[0]).filter(|r| gear.iter().all(|g| rack_of(g).as_ref() == Some(r)));
                let rack =
                    first.and_then(|id| Some((id.clone(), document.racks.get(id.as_str())?.ru_height)));
                let head = gear.first().copied().filter(|_| heads && name != REST);
                Part { is_one: name != REST, head, name, gear, rack }
            })
            .collect();
    }

    /// Two that pass the network on, where most of what hangs on the one also hangs on the other,
    /// or that both stand at the top.
    fn find_pairs(&mut self) {
        let mut shared: HashMap<(usize, usize), usize> = HashMap::new();
        for g in 0..self.gear.len() {
            let mut far: Vec<usize> = self.beside(g).into_iter().filter(|o| self.gear[*o].is_net()).collect();
            far.sort_unstable();
            for (n, a) in far.iter().enumerate().take(4) {
                for b in &far[n + 1..far.len().min(4)] {
                    *shared.entry((*a, *b)).or_default() += 1;
                }
            }
        }
        let tops: Vec<usize> = self
            .bands
            .iter()
            .copied()
            .filter(|b| self.gear[*b].is_net() && self.gear[*b].up.is_none())
            .collect();
        for (n, a) in tops.iter().enumerate().take(6) {
            for b in &tops[n + 1..tops.len().min(6)] {
                if self.gear[*a].kind == self.gear[*b].kind {
                    shared.entry((*a.min(b), *a.max(b))).or_insert(self.gear[*a].down.len());
                }
            }
        }
        let mut all: Vec<((usize, usize), usize)> = shared.into_iter().filter(|s| s.1 > 1).collect();
        all.sort_by_key(|((a, b), n)| (std::cmp::Reverse(*n), *a, *b));
        let pair = |((a, b), _): &((usize, usize), usize)| {
            Some(Together {
                name: format!("{} and {}", self.gear[*a].name, self.gear[*b].name),
                things: vec![self.gear[*a].thing?, self.gear[*b].thing?],
                fine: String::new(),
                bad: String::new(),
                dark: 0,
                is_open: false,
                open: 0,
            })
        };
        self.pairs = all.iter().take(12).filter_map(pair).collect();
    }

    /// Each feed with all that gives it, and what stops with it: that is what the Plan says of a
    /// failure of all that gives it.
    fn find_feeds(&mut self, document: &Document) {
        use nexmap_rack::gear::{Feed, feed_of_source, is_pdu, is_transfer_switch};
        let design = &self.design;
        // What is behind a transfer switch, or has its power from the other feed, does not fail with
        // its own. Neither does what has no power now. A switch of which nobody has said what it is
        // in helps nobody.
        let into =
            |node: usize| design.net.leads.iter().filter(move |l| l.power && l.to == node).map(|l| l.from);
        let fails_with = |thing: usize, feed: Feed| {
            let Some(node) = design.node(thing) else { return false };
            let other = |from: usize| {
                let device = design.net.nodes[from].device.as_ref().filter(|id| self.is_in_use(id));
                let device = device.and_then(|id| document.devices.get(id.as_str()));
                device.is_some_and(|d| match is_transfer_switch(d) {
                    true => into(from).any(|n| n != 0),
                    false => d.rack_id.is_some() && feed_of_source(d) != feed,
                })
            };
            !design.is_off(thing) && !into(node).any(other)
        };
        let on = |feed: Feed| -> Vec<usize> {
            let sources = self.gear.iter().filter_map(|g| {
                let device = document.devices.get(g.id.as_str())?;
                // A transfer switch goes on from the other feed, and what is only planned or out of use
                // gives nothing.
                let gives = (device.device_type == DeviceType::Ups || is_pdu(device))
                    && device.rack_id.is_some()
                    && !is_transfer_switch(device)
                    && self.is_in_use(&device.id);
                g.thing.filter(|t| gives && feed_of_source(device) == feed && fails_with(*t, feed))
            });
            sources.collect()
        };
        let all = Feed::BOTH.map(|feed| (feed, on(feed)));
        let both = all.iter().all(|(_, things)| !things.is_empty());
        let net = &design.net;
        let is_there = |t: usize| design.node(t).is_none_or(|n| net.status[n] == Status::InUse);
        let there: Vec<usize> = (0..design.things.len()).filter(|t| is_there(*t)).collect();
        let kind = |t: usize| design.node(t).map(|n| &net.nodes[n].kind);
        let has_none =
            |t: usize| matches!(kind(t), Some(Kind::Gear { .. } | Kind::Strip)) && design.is_off(t);
        let off = there.iter().filter(|t| has_none(**t)).count();
        let is_machine = |t: &usize| matches!(design.things[*t].is, Is::Machine(_));
        let machines: Vec<usize> = there.into_iter().filter(is_machine).collect();
        let devices = |n: usize| if n == 1 { "1 device".into() } else { format!("{n} devices") };
        let made = |feed: Feed, things: Vec<usize>| {
            let hangs = self.hangs_on(&things);
            let keys: Vec<Key> = things.iter().map(|t| design.things[*t].key.clone()).collect();
            let ask = Ask::new(design, &keys)?;
            let stops = |t: &usize| !design.is_off(*t) && ask.end(*t).is_finite();
            let dark = machines.iter().filter(|t| stops(t)).count();
            let go = if dark == 1 { "goes" } else { "go" };
            let gone = format!("{} {go} dark", devices(dark));
            let have = if off == 1 { "has" } else { "have" };
            let mut parts: Vec<String> = Vec::new();
            // The all-clear is only for where the Plan leaves nothing open.
            let open = ask.open_briefly(design);
            let is_unsure = ask.unsure(design) > 0;
            if dark > 0 {
                parts.push(if is_unsure {
                    format!("{gone}.")
                } else {
                    format!("No service stops, but {gone}.")
                });
            }
            parts.extend(open.clone().map(|o| o.1));
            let fine = if !parts.is_empty() {
                parts.join(" ")
            } else if design.net.has_open_racks {
                "Nothing stops that is on a power strip. Some racks have none yet.".into()
            } else if off > 0 {
                format!("Nothing more stops, but {} {have} no power even now.", devices(off))
            } else if !hangs {
                "Nothing hangs on it yet.".into()
            } else if both {
                "Nothing stops. Everything has the other feed.".into()
            } else {
                "Nothing stops. Everything has power from somewhere else too.".into()
            };
            let why = if both { "Not everything has the other feed" } else { "There is no other feed" };
            let bad = if dark == 0 { format!("{why}.") } else { format!("{why}: {gone}.") };
            let is_open = open.is_some();
            let (open, bad) = open.map_or((0, bad.clone()), |(n, words)| (n, format!("{bad} {words}")));
            Some(Together { name: format!("Feed {feed}"), things, fine, bad, dark, is_open, open })
        };
        let all = all.into_iter().filter(|(_, things)| !things.is_empty());
        self.feeds = all.filter_map(|(feed, things)| made(feed, things)).collect();
    }

    /// Whether a device is there, neither only planned nor out of use.
    fn is_in_use(&self, device: &Id) -> bool {
        let net = &self.design.net;
        net.of(device).is_none_or(|n| net.status[n] == Status::InUse)
    }

    /// Whether anything in use has its power from one of these, also over a strip.
    fn hangs_on(&self, sources: &[usize]) -> bool {
        let net = &self.design.net;
        let mut next: Vec<usize> = sources.iter().filter_map(|t| self.design.node(*t)).collect();
        let mut seen: HashSet<usize> = next.iter().copied().collect();
        while let Some(at) = next.pop() {
            for lead in net.leads.iter().filter(|l| l.power && l.from == at) {
                let is_there = net.status[lead.to] == Status::InUse;
                let Some(thing) = self.design.thing_of(lead.to).filter(|_| is_there) else { continue };
                if !matches!(self.design.things[thing].is, Is::Strip(_) | Is::Power(_)) {
                    return true;
                }
                if seen.insert(lead.to) {
                    next.push(lead.to);
                }
            }
        }
        false
    }

    /// Where everything is at one site, its name in front of every place says nothing.
    fn one_site(&mut self) {
        let mut named = self.sites.iter().filter(|s| !s.is_empty());
        let Some(first) = named.next().cloned() else { return };
        if named.any(|s| *s != first) {
            return;
        }
        let begin = format!("{first}, ");
        for place in &mut self.places {
            if let Some(rest) = place.strip_prefix(&begin) {
                *place = rest.to_owned();
            }
        }
    }

    /// "38 computers, 12 cameras", the most first.
    pub fn kinds(&self, all: impl IntoIterator<Item = usize>) -> String {
        let mut counts: Vec<(DeviceType, usize)> = Vec::new();
        for g in all {
            let kind = &self.gear[g].kind;
            match counts.iter_mut().find(|c| c.0 == *kind) {
                Some(c) => c.1 += 1,
                None => counts.push((kind.clone(), 1)),
            }
        }
        counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.as_str().cmp(b.0.as_str())));
        counts.iter().map(|(kind, n)| many(kind, *n)).collect::<Vec<_>>().join(", ")
    }

    /// "Desk, Laptop and Printer" of a few, and otherwise of how many kinds they are.
    pub fn those(&self, all: &[usize]) -> String {
        match all {
            [] => String::new(),
            [one] => self.gear[*one].name.clone(),
            [some @ .., last] if all.len() <= 4 => {
                let some: Vec<&str> = some.iter().map(|g| self.gear[*g].name.as_str()).collect();
                format!("{} and {}", some.join(", "), self.gear[*last].name)
            }
            _ => self.kinds(all.iter().copied()),
        }
    }

    pub fn at(&self, id: &Id) -> Option<usize> {
        self.by_id.get(id).copied()
    }

    /// The network that an address is in.
    pub fn net_of(&self, address: &str) -> Option<usize> {
        let ip: IpAddr = parse_host(address)?;
        let held = self.index.iter().filter(|(cidr, _)| cidr.contains(ip));
        held.max_by_key(|(cidr, _)| cidr.prefix()).map(|(_, net)| *net)
    }

    /// Follows each line from outside to the first gear of one's own.
    fn find_ways(&mut self) {
        let has_line = self.gear.iter().any(|g| g.kind == DeviceType::Isp);
        let is_line = |g: &Gear| match g.kind {
            DeviceType::Isp => true,
            // Some draw the internet as a cloud, and nothing else.
            DeviceType::Cloud => !has_line,
            _ => false,
        };
        let mut passed: HashSet<usize> = HashSet::new();
        for line in (0..self.gear.len()).filter(|i| is_line(&self.gear[*i])).collect::<Vec<_>>() {
            let mut chain = vec![line];
            passed.insert(line);
            let edges = loop {
                let at = chain[chain.len() - 1];
                let mut next: Vec<usize> = Vec::new();
                for wire in &self.gear[at].wires {
                    let far = self.wires[*wire].far(at).0;
                    if !passed.contains(&far) && !next.contains(&far) {
                        next.push(far);
                    }
                }
                match next.as_slice() {
                    [one] if is_between(&self.gear[*one].kind) && self.gear[*one].wires.len() <= 2 => {
                        passed.insert(*one);
                        chain.push(*one);
                    }
                    _ => break next,
                }
            };
            self.ways.push(Way { chain, edges, speed: String::new() });
        }
    }

    /// Hangs everything on what it is plugged into, from the way in outward.
    fn hang(&mut self) {
        let outside: HashSet<usize> = self.ways.iter().flat_map(|w| w.chain.iter().copied()).collect();
        let count = self.gear.len();
        let mut seen: HashSet<usize> = outside.clone();
        let mut next: VecDeque<usize> = VecDeque::new();
        for edge in self.ways.iter().flat_map(|w| w.edges.clone()) {
            if (self.gear[edge].is_net() || self.gear[edge].wires.len() > 2) && seen.insert(edge) {
                next.push_back(edge);
            }
        }
        let rank = |g: &Gear| match g.kind {
            DeviceType::Firewall => 0,
            DeviceType::Router => 1,
            DeviceType::Switch => 2,
            _ if g.is_net() => 3,
            _ => 4,
        };
        // Whatever the ways in do not lead to begins at its own firewall or router, also when
        // that has one cable only, and else at what the most goes through. That is the core,
        // and not whichever switch has the most plugged into it.
        let (mut edge, mut takes) = (vec![false; count], vec![0; count]);
        if let Some(document) = &self.design.document {
            for id in StressTest::new(document).exits() {
                if let Some(at) = self.by_id.get(id) {
                    edge[*at] = rank(&self.gear[*at]) < 2;
                }
            }
            for point in nexmap_engine::health::single_points(document) {
                if let Some(at) = self.by_id.get(&point.device) {
                    takes[*at] = point.isolates;
                }
            }
        }
        // Two that have only each other are joined all the same.
        let is_pair = |i: usize| match self.gear[i].wires.as_slice() {
            [one] => self.gear[self.wires[*one].far(i).0].wires.len() == 1,
            _ => false,
        };
        let mut starts: Vec<usize> = (0..count)
            .filter(|i| self.gear[*i].wires.len() > usize::from(!edge[*i]) || is_pair(*i))
            .collect();
        starts.sort_by_key(|i| {
            let own = &self.gear[*i];
            let first = if edge[*i] { rank(own) } else { 2 };
            let most = std::cmp::Reverse((takes[*i], own.wires.len()));
            (first, most, rank(own), *i)
        });
        let mut starts = starts.into_iter();
        loop {
            while let Some(at) = next.pop_front() {
                // What only ends a line has nothing on it.
                for far in self.beside(at) {
                    if seen.insert(far) {
                        let joined = self.gear[far].wires.iter().copied();
                        let to: Vec<usize> = joined.filter(|w| self.wires[*w].far(far).0 == at).collect();
                        self.gear[far].up = Some((at, to));
                        self.gear[at].down.push(far);
                        if self.gear[far].wires.len() > 1 {
                            next.push_back(far);
                        }
                    }
                }
            }
            match starts.find(|i| !seen.contains(i)) {
                Some(start) => {
                    seen.insert(start);
                    next.push_back(start);
                }
                None => break,
            }
        }
        // A server that is joined to the line itself is joined to something.
        let on_line: HashSet<usize> = self.ways.iter().flat_map(|w| w.edges.iter().copied()).collect();
        // Each before what hangs on it, and all of that before the next.
        let tops: Vec<usize> =
            (0..count).filter(|i| self.gear[*i].up.is_none() && !outside.contains(i)).collect();
        let first: Vec<usize> = self.ways.iter().flat_map(|w| w.edges.clone()).collect();
        let mut order: Vec<usize> = first.into_iter().filter(|e| tops.contains(e)).collect();
        order.extend(tops.into_iter().filter(|t| !self.gear[*t].down.is_empty()));
        let mut stack: Vec<usize> = order.into_iter().rev().collect();
        let mut done = HashSet::new();
        while let Some(at) = stack.pop() {
            if !done.insert(at) {
                continue;
            }
            let own = &self.gear[at];
            let holds = own.down.iter().any(|d| !self.is_client(*d));
            if holds || own.up.is_none() && (own.is_net() || on_line.contains(&at)) {
                self.bands.push(at);
            }
            stack.extend(own.down.iter().rev());
        }
        let power =
            |g: &Gear| matches!(g.thing.map(|t| self.design.things[t].is), Some(Is::Power(_) | Is::Strip(_)));
        let bands: HashSet<usize> = self.bands.iter().copied().collect();
        self.loose = (0..count)
            .filter(|i| {
                let own = &self.gear[*i];
                own.up.is_none() && !bands.contains(i) && !outside.contains(i) && !power(own)
            })
            .collect();
    }

    /// Joined over the air to an access point, which lists it.
    pub fn is_client(&self, at: usize) -> bool {
        let own = &self.gear[at];
        own.up.as_ref().is_some_and(|(up, wires)| {
            !self.gear[*up].is_net() && wires.iter().all(|w| self.wires[*w].air) && own.down.is_empty()
        })
    }

    /// What is joined to a piece of gear: by its ports first, then what says no port.
    fn beside(&self, at: usize) -> Vec<usize> {
        let mut found: Vec<((usize, u8, usize), usize)> = Vec::new();
        for (n, wire) in self.gear[at].wires.iter().enumerate() {
            let wire = &self.wires[*wire];
            let far = wire.far(at).0;
            let rank = (wire.near(at).unwrap_or(usize::MAX), u8::from(wire.air), n);
            match found.iter_mut().find(|f| f.1 == far) {
                Some(known) => known.0 = known.0.min(rank),
                None => found.push((rank, far)),
            }
        }
        found.sort_unstable();
        found.into_iter().map(|f| f.1).collect()
    }

    fn find_batteries(&mut self, document: &Document) {
        let net = &self.design.net;
        for (at, own) in self.gear.iter().enumerate() {
            let Some(thing) = own.thing else { continue };
            let Is::Power(lasts) = self.design.things[thing].is else { continue };
            let Some(node) = self.design.node(thing) else { continue };
            let mut feeds: Vec<(usize, String)> = Vec::new();
            let mut seen = HashSet::from([node]);
            let mut next = vec![node];
            while let Some(from) = next.pop() {
                for lead in net.leads.iter().filter(|l| l.power && l.from == from) {
                    if !seen.insert(lead.to) {
                        continue;
                    }
                    let device = net.nodes[lead.to].device.as_ref();
                    let Some(to) = device.and_then(|id| self.by_id.get(id)).copied() else { continue };
                    // A strip only gives on what it gets.
                    if matches!(self.gear[to].thing.map(|t| self.design.things[t].is), Some(Is::Strip(_))) {
                        next.push(lead.to);
                        continue;
                    }
                    let plug = document
                        .plugs
                        .iter()
                        .find(|p| p.device_id == self.gear[to].id && p.into_id.as_ref() == Some(&own.id));
                    let outlet = plug
                        .and_then(|p| p.outlet_id.as_ref())
                        .and_then(|o| document.devices.get(own.id.as_str())?.interface(o.as_str()));
                    feeds.push((to, outlet.map(|p| names::short(p.name.trim(), 24)).unwrap_or_default()));
                }
            }
            feeds.sort_by_key(|(to, _)| *to);
            let minutes = lasts.filter(|m| m.is_finite() && *m >= 1.);
            self.batteries.push(Battery { gear: at, feeds, minutes });
        }
    }
}

/// A place and those it is in, the nearest first.
fn way_up<'a>(document: &'a Document, place: &'a Location) -> Vec<&'a Location> {
    let mut out = vec![place];
    while let Some(up) =
        out[out.len() - 1].parent_id.as_ref().and_then(|id| document.locations.get(id.as_str()))
        && !out.iter().any(|l| l.id == up.id)
    {
        out.push(up);
    }
    out
}

/// "1G down, 500M up"
fn speed_words(link: &Link) -> String {
    let some = |text: &Option<String>, way: &str| {
        let text = names::short(text.as_deref().unwrap_or_default().trim(), 30);
        (!text.is_empty()).then(|| format!("{text} {way}"))
    };
    let both = [some(&link.speed_down, "down"), some(&link.speed_up, "up")];
    both.into_iter().flatten().collect::<Vec<_>>().join(", ")
}

/// What a thing inside a machine is called.
pub fn part_word(kind: &HardwareKind) -> &str {
    match kind {
        HardwareKind::Processor => "Processor",
        HardwareKind::Memory => "Memory",
        HardwareKind::Disk => "Disk",
        HardwareKind::Graphics => "Graphics",
        HardwareKind::Network => "Network",
        HardwareKind::Board => "Board",
        HardwareKind::Other(_) => "Also",
    }
}

/// A port that has no socket to draw: an antenna, or one for a screen or a keyboard.
fn no_socket(port: &nexmap_model::Interface) -> bool {
    let text = port.kind.as_deref().unwrap_or_default().to_lowercase();
    is_air(port.kind.as_deref())
        || ["usb", "hdmi", "displayport", "console", "serial"].iter().any(|w| text.contains(w))
}

type Tagged<'a> = &'a dyn Fn(&Id) -> Vec<usize>;

/// Both ends of a link: the device, its port, and the name of the port as it was written.
fn ends_in_words(link: &nexmap_model::Link) -> [(&Id, Option<&Id>, Option<&str>); 2] {
    [
        (&link.source_id, link.source_iface_id.as_ref(), said(&link.source_interface)),
        (&link.target_id, link.target_iface_id.as_ref(), said(&link.target_interface)),
    ]
}

fn said(text: &Option<String>) -> Option<&str> {
    text.as_deref().map(str::trim).filter(|t| !t.is_empty())
}

/// The ports with a cable or a link that leads to no other device, and the name of what it ends at.
fn cabled_to(
    document: &Document,
    by_id: &HashMap<Id, usize>,
    port_at: &HashMap<(usize, &str), usize>,
) -> Vec<((usize, usize), String)> {
    let wiring = Wiring::new(document);
    let mut out = Vec::new();
    for end in document.rack_cables.iter().flat_map(|c| [&c.a_end, &c.b_end]) {
        let Some(at) = by_id.get(&end.device_id) else { continue };
        let Some(port) = port_at.get(&(*at, end.iface_id.as_str())) else { continue };
        if wiring.leads_on(end).is_some() {
            continue;
        }
        let trace = wiring.trace(end);
        let last = trace.hops.last().and_then(|h| document.devices.get(h.port.device_id.as_str()));
        if let Some(last) = last.filter(|d| d.id != end.device_id) {
            out.push(((*at, *port), names::short(nexmap_engine::topology::display_name(last), 24)));
        }
    }
    // A link that is drawn to a panel, before anybody has put in the cable.
    for link in document.links.iter() {
        let ends = [(&link.source_id, &link.source_iface_id), (&link.target_id, &link.target_iface_id)];
        for ((device, port), (far, _)) in [(ends[0], ends[1]), (ends[1], ends[0])] {
            let Some(port) = port else { continue };
            let Some(at) = by_id.get(device).filter(|_| !by_id.contains_key(far)) else { continue };
            let Some(port) = port_at.get(&(*at, port.as_str())) else { continue };
            if let Some(far) = document.devices.get(far.as_str()) {
                out.push(((*at, *port), names::short(nexmap_engine::topology::display_name(far), 24)));
            }
        }
    }
    out
}

fn wires(
    document: &Document,
    gear: &[Gear],
    by_id: &HashMap<Id, usize>,
    port_at: &HashMap<(usize, &str), usize>,
    name_at: &HashMap<(usize, String), usize>,
    tagged: Tagged,
) -> Vec<Wire> {
    let wiring = Wiring::new(document);
    let end = |device: &Id, port: Option<&Id>| -> Option<(usize, Option<usize>)> {
        if let Some(at) = by_id.get(device) {
            return Some((*at, port.and_then(|p| port_at.get(&(*at, p.as_str())).copied())));
        }
        // Into a panel, and out of it wherever that leads.
        let start = PortRef { device_id: device.clone(), iface_id: port?.clone() };
        let (far, port) = wiring.leads_on(&start)?;
        let at = *by_id.get(&far.id)?;
        Some((at, port_at.get(&(at, port.id.as_str())).copied()))
    };
    let port = |(at, port): (usize, Option<usize>)| port.and_then(|p| gear[at].ports.get(p));
    let speed_of = |device: &Id, port: Option<&Id>| {
        let own = document.devices.get(device.as_str())?.interface(port?.as_str())?;
        normalize_speed(own.speed.as_deref()?)
    };
    let slower = |a: Option<String>, b: Option<String>| match (a, b) {
        (Some(a), Some(b)) => Some(if megabits(&a) <= megabits(&b) { a } else { b }),
        _ => None,
    };
    // A port that two links name in words is that of the first.
    let linked = document.links.iter().filter(|l| carries_network(l)).flat_map(ends_in_words);
    let mut taken: HashSet<(usize, usize)> = linked
        .filter_map(|(device, port, _)| end(device, Some(port?)).and_then(|(at, port)| Some((at, port?))))
        .collect();
    let mut out: Vec<Wire> = Vec::new();
    for link in document.links.iter().filter(|l| carries_network(l)) {
        let ends = ends_in_words(link).map(|(device, port, name)| {
            let (at, found) = end(device, port)?;
            let said = name.filter(|_| found.is_none() && port.is_none());
            let said = said.and_then(|n| name_at.get(&(at, names::short(n, 24).to_lowercase())).copied());
            Some((at, found.or(said.filter(|p| taken.insert((at, *p))))))
        });
        let [Some(a), Some(b)] = ends else { continue };
        if a.0 == b.0 {
            continue;
        }
        let mut nets = tagged(&link.id);
        if nets.is_empty() {
            nets = [a, b]
                .into_iter()
                .filter_map(port)
                .find(|p| !p.nets.is_empty())
                .map(|p| p.nets.clone())
                .unwrap_or_default();
        }
        let speed = link.bandwidth.as_deref().and_then(normalize_speed).or_else(|| {
            slower(
                speed_of(&link.source_id, link.source_iface_id.as_ref()),
                speed_of(&link.target_id, link.target_iface_id.as_ref()),
            )
        });
        let kind = link.link_type.as_deref().unwrap_or_default().trim();
        let plain =
            ["ethernet", "copper", "fibre", "fiber", "link"].iter().any(|w| kind.eq_ignore_ascii_case(w));
        let name = link.name.as_deref().unwrap_or_default().trim();
        let words = if !name.is_empty() {
            name
        } else if plain {
            ""
        } else {
            kind
        };
        out.push(Wire {
            ends: [a, b],
            speed,
            nets,
            air: is_air(link.link_type.as_deref()),
            power: carries_power(link),
            bond: link.lacp.as_deref().is_some_and(|t| !t.trim().is_empty()),
            words: names::short(words, 60),
        });
    }
    for circuit in wiring.circuits().into_iter().filter(|c| c.carries.is_network()) {
        let ends = [&circuit.a, &circuit.b].map(|e| end(&e.device_id, Some(&e.iface_id)));
        let [Some(a), Some(b)] = ends else { continue };
        if a.0 == b.0 {
            continue;
        }
        let turned = [b, a];
        // The diagram may have the same cable already, with its ports or without.
        if out.iter().any(|w| w.ends == [a, b] || w.ends == turned) {
            continue;
        }
        let bare = |w: &&mut Wire| {
            let same = [w.ends[0].0, w.ends[1].0];
            w.ends.iter().any(|e| e.1.is_none()) && (same == [a.0, b.0] || same == [b.0, a.0])
        };
        if let Some(wire) = out.iter_mut().find(bare) {
            wire.ends = if wire.ends[0].0 == a.0 { [a, b] } else { turned };
            continue;
        }
        let nets = [a, b].into_iter().filter_map(port).find(|p| !p.nets.is_empty());
        let nets = nets.map(|p| p.nets.clone()).unwrap_or_default();
        let speed = slower(
            speed_of(&circuit.a.device_id, Some(&circuit.a.iface_id)),
            speed_of(&circuit.b.device_id, Some(&circuit.b.iface_id)),
        );
        out.push(Wire {
            ends: [a, b],
            speed,
            nets,
            air: false,
            power: false,
            bond: false,
            words: String::new(),
        });
    }
    out
}
