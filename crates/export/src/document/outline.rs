//! What the document says, before it is set in any format.

use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    net::IpAddr,
};

use nexmap_engine::{
    LengthUnit, Severity, analyze_health,
    fit::{Module, cable::Family},
    health::single_points,
    ip::{Cidr, CidrIndex, parse_host, strip_prefix},
    topology::display_name,
    validate,
};
use nexmap_model::{Device, DeviceType, Document, Id, Lifecycle, PortRef, Rack, Subnet};
use nexmap_plan::{
    colour::parse_vlan_list,
    places::Located,
    sites::{self, Level},
};
use nexmap_rack::{
    Fleet, areas,
    budget::{power_words, rack_budget},
    gear::kind_label,
    joining::facts,
    mounting,
    power::{kilos, kilowatts},
    schedules::Scope,
    trace::{Wiring, unsettled_links},
};
use nexmap_running::{
    net::Planned,
    plan::{Alones, Design, Weights},
};

use crate::{
    Stamp,
    names::{filled, line, plural, plural_as, short},
    rules::{self, Status},
    services,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl Table {
    fn new(columns: &[&str], rows: Vec<Vec<String>>) -> Option<Self> {
        Some(Self { columns: columns.iter().map(|c| (*c).to_owned()).collect(), rows })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Section {
    /// Unique in the document, for links to it.
    pub id: String,
    pub title: String,
    pub intro: String,
    /// Headline figures: a value and what it counts.
    pub figures: Vec<(String, String)>,
    pub paragraphs: Vec<String>,
    pub bullets: Vec<String>,
    pub table: Option<Table>,
    pub sections: Vec<Section>,
}

impl Section {
    fn new(title: &str) -> Self {
        Self { title: title.into(), ..Self::default() }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outline {
    pub title: String,
    pub subtitle: String,
    pub sections: Vec<Section>,
}

/// Port maps list at most this many devices; the rest are counted.
const MOST_PORT_MAPS: usize = 200;

/// Orders names the way people do: "sw-2" before "sw-10", ignoring case.
pub(crate) fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let number = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut digits = String::new();
                    while let Some(d) = it.next_if(char::is_ascii_digit) {
                        digits.push(d);
                    }
                    digits.trim_start_matches('0').to_owned()
                };
                let (x, y) = (number(&mut a), number(&mut b));
                let order = x.len().cmp(&y.len()).then_with(|| x.cmp(&y));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                let order = x.to_lowercase().cmp(y.to_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                a.next();
                b.next();
            }
        }
    }
}

fn own(text: &Option<String>) -> String {
    text.clone().unwrap_or_default()
}

fn category(kind: &DeviceType) -> usize {
    use DeviceType::*;
    match kind {
        Router | Switch | Firewall | AccessPoint | WirelessController | LoadBalancer | Modem | Isp
        | InternetGateway | NatGateway | VpnGateway | SdwanEdge | CellularRouter | MediaConverter
        | PoeInjector | NetworkTap | TimeServer | SatelliteTerminal | MicrowaveLink | BaseStation | Dslam
        | Olt | Ont | OpticalMux | IntrusionDetection | AccessControl | WebFirewall | Proxy | IotGateway => 0,
        Server | Vm | Container | Kubernetes | PhoneSystem | WebApp | ApiGateway | Serverless | Queue
        | MessageBroker | Cache | Dns | Identity | SecretStore | Monitoring | MailServer => 1,
        Storage | Nas | ManagedDb | ObjectStorage | VideoRecorder | Repository => 2,
        EndUser | Laptop | IpPhone | Mobile | Printer | Camera | Iot | KvmSwitch | PointOfSale
        | DigitalSign | Tv | ConferenceUnit | Projector | SetTopBox | MediaPlayer | Speaker | Plc
        | Machine | Sensor | Meter | EvCharger | DoorController | Intercom | SmartSpeaker | Thermostat
        | Doorbell | Light | GameConsole | Wearable | Appliance => 3,
        Cloud | Vpc | CloudSubnet | RouteTable | SecurityGroup | Cdn => 4,
        DeviceType::Rack | PatchPanel | Ups => 5,
        Generic | Other(_) => 6,
    }
}

const CATEGORIES: [&str; 7] =
    ["Network", "Compute", "Storage", "Endpoints", "Cloud", "Rack and power", "Other"];

/// Builds the document.
pub fn outline(document: &Document, stamp: impl Into<Stamp>) -> Outline {
    let name = line(&document.project.name, 200);
    let name = if name.is_empty() { "Untitled project".to_owned() } else { name };
    let Stamp { date, author } = stamp.into();
    let racks_only = super::is_only_racks(document);
    let what = if racks_only { "rack" } else { "network" };
    // Built is what stands there. Where something is still to come, it says so.
    let planned = document.devices.iter().filter(|d| d.status == Some(Lifecycle::Planned)).count();
    let kind = match planned {
        0 => format!("As-built {what} document"),
        n if n == document.devices.len() => format!("Document of a planned {what}"),
        n => format!("Document of a {what} with {} still planned", plural(n, "device")),
    };
    let mut subtitle = format!("{kind}, {}", short(&date, 10));
    let author = short(&author, 80);
    if !author.is_empty() {
        subtitle.push_str(&format!(", by {author}"));
    }
    let organisation = crate::logo::organisation(document);
    if !organisation.is_empty() {
        subtitle.push_str(&format!(", {organisation}"));
    }
    let empty = document.devices.is_empty()
        && document.links.is_empty()
        && document.subnets.is_empty()
        && document.vlans.is_empty()
        && document.racks.is_empty()
        && document.services.is_empty();
    let mut sections = Vec::new();
    if empty {
        let mut summary = Section::new("Summary");
        summary
            .paragraphs
            .push("This design is empty: it has no devices, links, subnets, VLANs or racks yet.".into());
        sections.push(summary);
    } else {
        let findings = validate(document);
        let points = single_points(document);
        // Asked once, as the first page and the list of what stops the most go by the same.
        let design = Design::new(document);
        let weights = Weights::until(&design, &crate::progress::stopper());
        crate::progress::check();
        let weights = weights.unwrap_or_default();
        let alones = Alones::new(document, &points, &design, &weights, &crate::progress::stopper());
        crate::progress::check();
        let alones = alones.unwrap_or_default();
        if racks_only {
            sections.push(rack_summary(document));
        } else {
            sections.push(summary(document, &findings, &alones));
            sections.extend(health(document, &alones));
        }
        sections.extend(inventory(document));
        sections.extend(inside(document));
        sections.extend(running(document, (&design, &weights)));
        sections.extend(addresses(document));
        sections.extend(vlans(document));
        let unsettled = unsettled_links(document);
        sections.extend([connections(document), port_maps(document)].into_iter().flatten().map(|own| {
            let more = unsettled.as_deref().filter(|_| !document.links.is_empty());
            Section { intro: own.intro.clone() + &more.map(|w| format!(" {w}")).unwrap_or_default(), ..own }
        }));
        sections.extend(racks(document));
        sections.extend(cable_power(document));
        sections.push(review(document, findings));
        sections.extend(declared(document));
    }
    let notes: Vec<String> = document
        .project
        .description
        .lines()
        .map(|l| line(l, 4000))
        .filter(|l| !l.is_empty())
        .take(500)
        .collect();
    if !notes.is_empty() {
        sections.push(Section { paragraphs: notes, ..Section::new("Notes") });
    }
    let mut used = HashSet::new();
    sections.iter_mut().for_each(|s| name_ids(s, &mut used));
    Outline { title: name, subtitle, sections }
}

/// Gives every section an id made from its title, in reading order.
fn name_ids(section: &mut Section, used: &mut HashSet<String>) {
    let mut base = String::new();
    for c in section.title.to_lowercase().chars().take(60) {
        if c.is_ascii_alphanumeric() {
            base.push(c);
        } else if !base.is_empty() && !base.ends_with('-') {
            base.push('-');
        }
    }
    let base = base.trim_end_matches('-');
    let base = if base.is_empty() { "section" } else { base };
    let mut id = base.to_owned();
    let mut n = 2;
    while !used.insert(id.clone()) {
        id = format!("{base}-{n}");
        n += 1;
    }
    section.id = id;
    section.sections.iter_mut().for_each(|s| name_ids(s, used));
}

fn rack_summary(document: &Document) -> Section {
    let fleet = Fleet::new(document);
    let budgets: Vec<_> =
        document.racks.iter().map(|r| rack_budget(r, fleet.gear_in(r.id.as_str()))).collect();
    let used: i64 = budgets.iter().map(|b| i64::from(b.used)).sum();
    let height: i64 = budgets.iter().map(|b| i64::from(b.height)).sum();
    let watts = budgets.iter().map(|b| b.watts).sum::<f64>() + 0.;
    let mut section = Section::new("Summary");
    section.figures = vec![
        (document.racks.len().to_string(), "Racks".into()),
        (document.devices.len().to_string(), "Devices".into()),
        (document.rack_cables.len().to_string(), "Cables".into()),
        (format!("{used} of {height}"), "Units used".into()),
        (power_words(watts, budgets.iter().map(|b| b.gear).sum(), None), "Power".into()),
    ];
    section
}

/// Whether anything says what hangs on what.
fn is_joined(document: &Document) -> bool {
    !document.links.is_empty()
        || !document.rack_cables.is_empty()
        || !document.plugs.is_empty()
        || !document.services.is_empty()
}

/// What to say where nothing takes several others with it, at the top and over the numbers.
fn calm(document: &Document, alones: &Alones) -> [String; 2] {
    if !is_joined(document) {
        return [
            "What fails together is not known yet.",
            "What fails together is not known yet: no device is joined to another, and nothing says what runs here.",
        ]
        .map(Into::into);
    }
    let said = if let Some(name) = &alones.beside {
        let said = format!("No device of yours takes several others with it, but {} does.", short(name, 80));
        [said.clone(), said]
    } else if alones.little {
        ["No device takes more than one other with it when it fails."; 2].map(Into::into)
    } else {
        ["No single points of failure found.", "No one device takes others off the network when it fails."]
            .map(Into::into)
    };
    if alones.open.is_empty() {
        return said;
    }
    // None is only what is known then.
    let known = said.map(|s| format!("{}, as far as is written down.", s.trim_end_matches('.')));
    let [first, second] = known;
    [format!("{first} {}", alones.open.join(" ")), second]
}

fn summary(document: &Document, findings: &[nexmap_engine::Issue], alones: &Alones) -> Section {
    let mut section = Section::new("Summary");
    let count = |n: usize, name: &str| (n.to_string(), name.to_owned());
    section.figures = vec![
        count(document.devices.len(), "Devices"),
        count(document.links.len(), "Links"),
        count(document.subnets.len(), "Subnets"),
        count(document.vlans.len(), "VLANs"),
        count(document.racks.len(), "Racks"),
    ];
    let across = match sites::split_where(document, Level::Site, |_| true).places() {
        0 => String::new(),
        n => format!(" across {}", plural(n, sites::word_for_places(document))),
    };
    let risk = match alones.all.as_slice() {
        [] => calm(document, alones)[0].clone(),
        all => {
            let risk =
                format!("{}.", plural_as(all.len(), "single point of failure", "single points of failure"));
            // What people notice are the services.
            let worst = all.iter().max_by_key(|a| (a.services, std::cmp::Reverse(&a.device)));
            let said = match worst.filter(|a| a.services > 0) {
                Some(a) => {
                    let name = document.devices.get(a.device.as_str()).map_or("one", display_name);
                    let verb = if a.services == 1 { "stops" } else { "stop" };
                    format!("{risk} If {name} stops, {} {verb} with it.", plural(a.services, "service"))
                }
                None => risk,
            };
            if alones.open.is_empty() { said } else { format!("{said} {}", alones.open.join(" ")) }
        }
    };
    let level = |s: Severity| findings.iter().filter(|i| i.severity() == s).count();
    let review: Vec<String> =
        [(Severity::Error, "error"), (Severity::Warning, "warning"), (Severity::Info, "note")]
            .into_iter()
            .map(|(s, word)| (level(s), word))
            .filter(|(n, _)| *n > 0)
            .map(|(n, word)| plural(n, word))
            .collect();
    let review = match review.as_slice() {
        [] => "Validation found nothing to review.".to_owned(),
        [one] => format!("{one} to review."),
        [first @ .., last] => format!("{} and {last} to review.", first.join(", ")),
    };
    section.paragraphs.push(format!("{}{across}. {risk} {review}", plural(document.devices.len(), "device")));
    let mut counts = [0usize; CATEGORIES.len()];
    document.devices.iter().for_each(|d| counts[category(&d.device_type)] += 1);
    let rows = CATEGORIES
        .iter()
        .zip(counts)
        .filter(|(_, n)| *n > 0)
        .map(|(c, n)| vec![(*c).to_owned(), n.to_string()])
        .collect();
    section.table = Table::new(&["Kind of device", "Count"], rows);
    section
}

fn health(document: &Document, alones: &Alones) -> Option<Section> {
    if document.devices.is_empty() {
        return None;
    }
    let health = analyze_health(document);
    let mut section = Section::new("Health and risks");
    let points = match alones.all.len() {
        0 if !alones.open.is_empty() => "None known".to_owned(),
        n => n.to_string(),
    };
    section.figures = vec![(points, "Single points of failure".into())];
    section.bullets.extend(alones.open.iter().cloned());
    // A diagram without a link has nothing to give a number to.
    if document.links.is_empty() {
        section.bullets.push("No links are drawn on the diagram, so the network has no score.".into());
    } else {
        let score = alones.score(health.score).map_or("Not known".into(), |score| format!("{score} / 100"));
        section.figures.insert(0, (score, "Topology score".into()));
        section.figures.extend([
            (health.critical_links.len().to_string(), "Links with no backup".into()),
            (health.conflicting_links.len().to_string(), "Links that disagree".into()),
        ]);
        if !document.rack_cables.is_empty() {
            section.bullets.push(
                "The numbers about links are those of the diagram. A cable that is only in the racks is not in them."
                    .into(),
            );
        }
    }
    if health.segments > 1 {
        section.bullets.push(format!(
            "The linked devices form {} separate groups with no path between them.",
            health.segments
        ));
    }
    if health.scan_derived {
        section.bullets.push(
            "Some links were guessed from a scan and not confirmed, so read these results with care.".into(),
        );
    }
    if alones.all.is_empty() {
        section.intro = calm(document, alones)[1].clone();
    } else {
        section.intro = "Devices that take others with them when they fail, worst first.".into();
        // A column for the services only where one stops.
        let services = alones.all.iter().any(|a| a.services > 0);
        let rows = alones
            .all
            .iter()
            .map(|a| {
                let device = document.devices.get(a.device.as_str());
                let mut row = vec![
                    device.map_or_else(|| a.device.to_string(), |d| display_name(d).to_owned()),
                    device.map_or("", |d| kind_label(d)).to_owned(),
                ];
                row.extend(services.then(|| a.services.to_string()));
                row.push(match a.theirs {
                    0 => a.devices.to_string(),
                    n => format!("{}, and {n} more at a provider", a.devices),
                });
                row
            })
            .collect();
        let mut columns = vec!["Device", "Type"];
        columns.extend(services.then_some("Services that stop"));
        columns.push("Devices that stop or are cut off");
        section.table = Table::new(&columns, rows);
    }
    section.bullets.extend(health.granted);
    section.bullets.extend(nexmap_running::net::planned_in_health(document));
    Some(section)
}

fn inventory(document: &Document) -> Option<Section> {
    const COLUMNS: [&str; 10] =
        ["Name", "Type", "Vendor", "Model", "Role", "Location", "Address", "Status", "Serial", "Asset tag"];
    if document.devices.is_empty() {
        return None;
    }
    let located = Located::of(document);
    let place = |d: &Device| located.heading(d).to_owned();
    let mut groups: BTreeMap<String, Vec<&Device>> = BTreeMap::new();
    document.devices.iter().for_each(|d| groups.entry(place(d)).or_default().push(d));
    let table = |devices: &mut Vec<&Device>| {
        devices.sort_by(|a, b| natural(&a.name, &b.name));
        let rows = devices
            .iter()
            .map(|d| {
                vec![
                    display_name(d).to_owned(),
                    kind_label(d).to_owned(),
                    own(&d.vendor),
                    own(&d.model),
                    own(&d.role),
                    located.say(d).to_owned(),
                    own(&d.management_ip),
                    d.status.as_ref().map_or("", |s| s.as_str()).to_owned(),
                    own(&d.serial),
                    own(&d.asset_tag),
                ]
            })
            .collect();
        Table::new(&COLUMNS, rows)
    };
    let mut section = Section::new("Device inventory");
    section.intro = format!("{}, by location and then name.", plural(document.devices.len(), "device"));
    if groups.len() == 1 {
        section.table = groups.values_mut().next().and_then(table);
        return Some(section);
    }
    // Gear without a place comes last, so that named sites lead.
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by(|a, b| a.0.is_empty().cmp(&b.0.is_empty()).then_with(|| natural(&a.0, &b.0)));
    section.sections = groups
        .into_iter()
        .map(|(place, mut devices)| Section {
            intro: plural(devices.len(), "device"),
            table: table(&mut devices),
            ..Section::new(if place.is_empty() { "No location" } else { &place })
        })
        .collect();
    Some(section)
}

/// What each machine is made of, where anybody has written that down.
fn inside(document: &Document) -> Option<Section> {
    let joined =
        |all: Vec<String>| all.into_iter().filter(|t| !t.trim().is_empty()).collect::<Vec<_>>().join("; ");
    let net = |vlan: Option<i64>| {
        let own = document.vlans.iter().find(|v| Some(v.vlan_id) == vlan);
        own.map(|v| format!(" ({})", v.name))
            .or_else(|| vlan.map(|v| format!(" (VLAN {v})")))
            .unwrap_or_default()
    };
    let mut rows: Vec<Vec<String>> = document
        .devices
        .iter()
        .map(|d| {
            let pool = |p: &nexmap_model::Pool| {
                let more = [filled(p.layout.as_deref()), filled(p.size.as_deref())];
                std::iter::once(p.name.as_str())
                    .chain(more.into_iter().flatten())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            vec![
                display_name(d).to_owned(),
                own(&d.hostname),
                own(&d.system),
                joined(d.hardware.iter().map(nexmap_model::Hardware::words).collect()),
                joined(d.pools.iter().map(pool).collect()),
                joined(d.wifi.iter().map(|w| format!("{}{}", w.name, net(w.vlan))).collect()),
            ]
        })
        .filter(|r| r[1..].iter().any(|t| !t.is_empty()))
        .collect();
    if rows.is_empty() {
        return None;
    }
    rows.sort_by(|a, b| natural(&a[0], &b[0]));
    let titles = ["Device", "Name in the network", "System", "Inside it", "Storage", "Wi-Fi"];
    Some(Section { table: Table::new(&titles, rows), ..Section::new("System and hardware") })
}

/// A table without the last column where it says nothing.
fn with_all(titles: &[&str], mut rows: Vec<Vec<String>>) -> Option<Table> {
    let has_last = rows.iter().any(|r| r.last().is_some_and(|c| !c.is_empty()));
    let count = titles.len() - usize::from(!has_last);
    rows.iter_mut().for_each(|r| r.truncate(count));
    Table::new(&titles[..count], rows)
}

/// What runs on the machines, how to look after it, and what stops the most.
fn running(document: &Document, weighed: (&Design, &Weights)) -> Option<Section> {
    if document.services.is_empty() {
        return None;
    }
    let mut section = Section::new("What runs here");
    section.intro = "Each service: what it runs on, what it answers on, and what it needs.".into();
    section.table = Table::new(&services::COLUMNS.map(|(title, _)| title), services::list(document));
    let care = services::care(document);
    if !care.is_empty() {
        section.sections.push(Section {
            intro: "Where the data is, how it is kept safe, and how to start the service again.".into(),
            table: Table::new(&["Service", "Data", "Backup", "How to start it", "Notes"], care),
            ..Section::new("Looking after it")
        });
    }
    let reached = services::reached(document);
    if !reached.is_empty() {
        section.sections.push(Section {
            intro: "From where each service can be reached, as far as anybody has said.".into(),
            table: Table::new(&["Service", "Name for people", "Reached from", "Through"], reached),
            ..Section::new("What can be reached")
        });
    }
    let people = services::people(document);
    if !people.is_empty() {
        section.sections.push(Section {
            table: with_all(&["Who", "How many", "Uses", "Needs, and is not here"], people),
            ..Section::new("Who uses it")
        });
    }
    let moves = services::moves(document);
    if !moves.is_empty() {
        section.sections.push(Section {
            intro:
                "These go on in another place when the first one is gone, as long as what they need is there."
                    .into(),
            table: Table::new(&["Service", "Runs on", "Can move to"], moves),
            ..Section::new("What can move")
        });
    }
    let (back, about) = services::after_a_power_cut(document);
    if back.len() > 1 || back.len() == 1 && about.is_some() {
        let mut intro =
            "Start these in this order. What others wait for comes first, and nothing before what it needs."
                .to_owned();
        if let Some(about) = about {
            intro = format!("{intro} {about}");
        }
        section.sections.push(Section {
            intro,
            table: Table::new(&["Order", "Start", "On"], back),
            ..Section::new("After a power cut")
        });
    }
    let (mut heavy, more, planned, granted) = services::heaviest(document, weighed, 10);
    // Where nothing in use hangs on anything, that is said if something planned would.
    if let (true, Planned::Some(_), Some(words)) = (heavy.is_empty(), planned, planned.words()) {
        section.sections.push(Section { intro: words, ..Section::new("What stops the most") });
    }
    if !heavy.is_empty() {
        let intro =
            "What takes the most others with it when it stops, by services, then devices, then people.";
        let intro = match more {
            0 => intro.to_owned(),
            1 => format!("{intro} One more takes others with it."),
            n => format!("{intro} {n} more take others with them."),
        };
        let beside = planned.words().into_iter().chain(granted);
        let intro = beside.fold(intro, |intro, words| format!("{intro} {words}"));
        let mut titles = vec![
            "If this stops",
            "Services that stop too",
            "People who notice",
            "Devices that stop",
            "Lose the network or the internet",
        ];
        // A column for the parts only where something falls into some.
        if heavy.iter().any(|row| !row[5].is_empty()) {
            titles.push("Parts that cannot reach each other");
        } else {
            heavy.iter_mut().for_each(|row| row.truncate(5));
        }
        section.sections.push(Section {
            intro,
            table: Table::new(&titles, heavy),
            ..Section::new("What stops the most")
        });
    }
    Some(section)
}

struct Use {
    text: String,
    ip: Option<IpAddr>,
    device: String,
    port: String,
}

fn addresses(document: &Document) -> Option<Section> {
    let mut uses: Vec<Use> = Vec::new();
    for d in document.devices.iter() {
        let own = d.management_ip.as_deref().map(|ip| (ip, "Management"));
        let ports = d.interfaces.iter().filter_map(|p| Some((p.ip.as_deref()?, p.name.as_str())));
        for (text, port) in own.into_iter().chain(ports).filter(|(ip, _)| !ip.trim().is_empty()) {
            uses.push(Use {
                text: strip_prefix(text.trim()).to_owned(),
                ip: parse_host(text),
                device: display_name(d).to_owned(),
                port: port.to_owned(),
            });
        }
    }
    // What runs has addresses too. A name such as cloud.example.org is no address.
    for s in document.services.iter() {
        let Some((text, ip)) = s.address.as_deref().and_then(|a| Some((a, parse_host(a)?))) else { continue };
        uses.push(Use {
            text: strip_prefix(text.trim()).to_owned(),
            ip: Some(ip),
            device: s.name.clone(),
            port: "Service".into(),
        });
    }
    if document.subnets.is_empty() && uses.is_empty() {
        return None;
    }
    uses.sort_by(|a, b| {
        let rank = |u: &Use| (u.ip.is_none(), u.ip);
        rank(a).cmp(&rank(b)).then_with(|| a.text.cmp(&b.text)).then_with(|| natural(&a.device, &b.device))
    });
    let mut subnets: Vec<(&Subnet, Option<Cidr>)> =
        document.subnets.iter().map(|s| (s, Cidr::parse(&s.cidr))).collect();
    subnets.sort_by_key(|(_, c)| (c.is_none(), c.map(|c| (c.network(), c.prefix()))));
    let index: CidrIndex<usize> =
        subnets.iter().enumerate().filter_map(|(i, (_, c))| Some(((*c)?, i))).collect();
    let mut inside: Vec<Vec<&Use>> = vec![Vec::new(); subnets.len()];
    let mut outside: Vec<&Use> = Vec::new();
    for u in &uses {
        match u.ip.and_then(|ip| index.best(ip)) {
            Some((_, i)) => inside[*i].push(u),
            None => outside.push(u),
        }
    }
    let table = |list: &[&Use]| {
        let rows = list.iter().map(|u| vec![u.text.clone(), u.device.clone(), u.port.clone()]).collect();
        Table::new(&["Address", "Device", "Port"], rows)
    };
    let names: HashMap<i64, &str> = document.vlans.iter().map(|v| (v.vlan_id, v.name.as_str())).collect();
    let mut section = Section::new("IP plan");
    if !subnets.is_empty() {
        section.intro = "Room in each subnet, without its network and broadcast addresses.".into();
        let rows = subnets
            .iter()
            .zip(&inside)
            .map(|((s, cidr), inside)| {
                let vlan = s.vlan_id.map_or(String::new(), |id| match names.get(&id) {
                    Some(name) if !name.trim().is_empty() => format!("{id} ({name})"),
                    _ => id.to_string(),
                });
                let mut row = vec![own(&s.name), s.cidr.clone(), own(&s.gateway), vlan];
                match cidr {
                    // Nobody counts the room in an IPv6 subnet.
                    Some(c) if !c.is_ipv4() && c.prefix() < 100 => {
                        let used: HashSet<_> = inside.iter().filter_map(|u| u.ip).collect();
                        row.extend(["–".into(), used.len().to_string(), "–".into(), "–".into()]);
                    }
                    Some(c) => {
                        let gateway = s.gateway.as_deref().and_then(parse_host);
                        let usage = c.usage(inside.iter().filter_map(|u| u.ip), gateway);
                        row.extend([
                            (usage.used + usage.free).to_string(),
                            usage.used.to_string(),
                            usage.free.to_string(),
                            format!("{}%", (usage.fraction() * 100.).round()),
                        ]);
                    }
                    None if s.cidr.trim().is_empty() => row.push("no range written down".into()),
                    None => row.push("not a valid subnet".into()),
                }
                row
            })
            .collect();
        section.table =
            Table::new(&["Name", "Subnet", "Gateway", "VLAN", "Hosts", "Used", "Free", "Used %"], rows);
    }
    let words = |all: Option<&Vec<nexmap_model::MayReach>>| nexmap_running::typed::reach_words(document, all);
    let vlans = document.vlans.iter().map(|v| (v.name.clone(), words(v.may_reach.as_ref())));
    let others = document
        .subnets
        .iter()
        .map(|s| (filled(s.name.as_deref()).unwrap_or(&s.cidr).to_owned(), words(s.may_reach.as_ref())));
    let rules: Vec<Vec<String>> =
        vlans.chain(others).filter(|r| !r.1.is_empty()).map(|(name, words)| vec![name, words]).collect();
    if !rules.is_empty() {
        section.sections.push(Section {
            table: Table::new(&["Network", "May reach"], rules),
            ..Section::new("What may reach what")
        });
    }
    for ((s, _), list) in subnets.iter().zip(&inside).filter(|(_, l)| !l.is_empty()) {
        let title = match filled(s.name.as_deref()) {
            Some(name) => format!("{name} ({})", s.cidr),
            None => s.cidr.clone(),
        };
        let intro = format!("{} in use.", plural(list.len(), "address"));
        section.sections.push(Section { intro, table: table(list), ..Section::new(&title) });
    }
    if !outside.is_empty() {
        section.sections.push(Section {
            intro: "These are in no declared subnet, or are not valid addresses.".into(),
            table: table(&outside),
            ..Section::new("Outside any subnet")
        });
    }
    Some(section)
}

fn vlans(document: &Document) -> Option<Section> {
    if document.vlans.is_empty() {
        return None;
    }
    let mut ports: HashMap<i64, usize> = HashMap::new();
    let tagged = document.devices.iter().flat_map(|d| &d.interfaces).filter_map(|p| p.vlan);
    tagged.for_each(|v| *ports.entry(v.into()).or_default() += 1);
    let known: BTreeSet<u16> = document.vlans.iter().filter_map(|v| u16::try_from(v.vlan_id).ok()).collect();
    let mut links: HashMap<i64, usize> = HashMap::new();
    for l in document.links.iter() {
        let mut ids = parse_vlan_list(l.vlan.as_deref().unwrap_or_default(), &known);
        ids.extend(parse_vlan_list(l.native_vlan.as_deref().unwrap_or_default(), &known));
        ids.into_iter().for_each(|v| *links.entry(v.into()).or_default() += 1);
    }
    let mut subnets: HashMap<i64, Vec<String>> = HashMap::new();
    for s in document.subnets.iter() {
        if let Some(id) = s.vlan_id {
            let text = filled(s.name.as_deref()).map_or(s.cidr.clone(), |n| format!("{n} ({})", s.cidr));
            subnets.entry(id).or_default().push(text);
        }
    }
    let mut vlans: Vec<_> = document.vlans.iter().collect();
    vlans.sort_by(|a, b| a.vlan_id.cmp(&b.vlan_id).then_with(|| natural(&a.name, &b.name)));
    let count = |map: &HashMap<i64, usize>, id| map.get(&id).copied().unwrap_or(0).to_string();
    let rows = vlans
        .into_iter()
        .map(|v| {
            vec![
                v.vlan_id.to_string(),
                v.name.clone(),
                subnets.get(&v.vlan_id).map_or(String::new(), |s| s.join(", ")),
                count(&ports, v.vlan_id),
                count(&links, v.vlan_id),
            ]
        })
        .collect();
    Some(Section {
        table: Table::new(&["ID", "Name", "Subnets", "Ports", "Links"], rows),
        ..Section::new("VLANs")
    })
}

/// The name of a link's port, and its speed when it is a real port.
fn end<'a>(
    document: &'a Document,
    id: &Id,
    iface: Option<&Id>,
    typed: &'a Option<String>,
) -> (&'a str, &'a str, &'a str) {
    let Some(device) = document.devices.get(id.as_str()) else { return ("missing device", "", "") };
    let port = iface.and_then(|i| device.interface(i.as_str()));
    let name = port.map(|p| p.name.as_str()).or(typed.as_deref()).unwrap_or_default();
    (display_name(device), name, port.and_then(|p| p.speed.as_deref()).unwrap_or_default())
}

/// ", on to sw-1 Gi1/0/5" for a link that ends at a port of a patch panel, where a cable goes on.
fn onward(wiring: &Wiring, panel: &Id, port: Option<&Id>, from: &Id) -> String {
    let at = port.map(|p| PortRef { device_id: panel.clone(), iface_id: p.clone() });
    let far = at.and_then(|at| wiring.leads_on(&at)).filter(|(d, _)| d.id != *from);
    far.map_or(String::new(), |(d, p)| format!(", on to {} {}", display_name(d), p.name))
}

fn connections(document: &Document) -> Option<Section> {
    if document.links.is_empty() {
        return None;
    }
    let wiring = Wiring::new(document);
    let mut rows: Vec<Vec<String>> = document
        .links
        .iter()
        .map(|l| {
            let a = end(document, &l.source_id, l.source_iface_id.as_ref(), &l.source_interface);
            let b = end(document, &l.target_id, l.target_iface_id.as_ref(), &l.target_interface);
            let native = filled(l.native_vlan.as_deref()).map(|n| format!("native {n}"));
            let vlan: Vec<String> =
                filled(l.vlan.as_deref()).map(str::to_owned).into_iter().chain(native).collect();
            let speed = filled(l.bandwidth.as_deref()).or(filled(Some(a.2))).or(filled(Some(b.2)));
            vec![
                a.0.to_owned(),
                a.1.to_owned() + &onward(&wiring, &l.source_id, l.source_iface_id.as_ref(), &l.target_id),
                b.0.to_owned(),
                b.1.to_owned() + &onward(&wiring, &l.target_id, l.target_iface_id.as_ref(), &l.source_id),
                own(&l.name),
                speed.unwrap_or_default().to_owned(),
                own(&l.link_type),
                l.mode.as_ref().map_or("", |m| m.as_str()).to_owned(),
                vlan.join(", "),
                own(&l.circuit_id),
            ]
        })
        .collect();
    rows.sort_by(|a, b| {
        a.iter()
            .zip(b)
            .take(4)
            .map(|(a, b)| natural(a, b))
            .find(|o| *o != Ordering::Equal)
            .unwrap_or(Ordering::Equal)
    });
    Some(Section {
        intro: format!("{}, sorted by the device they start from.", plural(rows.len(), "link")),
        table: Table::new(
            &["From", "Port", "To", "Port", "Name", "Speed", "Type", "Mode", "VLAN", "Circuit"],
            rows,
        ),
        ..Section::new("Connections")
    })
}

fn port_maps(document: &Document) -> Option<Section> {
    let mut devices: Vec<&Device> = document.devices.iter().filter(|d| !d.interfaces.is_empty()).collect();
    if devices.is_empty() {
        return None;
    }
    // What is at the far end of each port, by the port's id or by its typed name.
    let mut far: HashMap<(&str, String), Vec<String>> = HashMap::new();
    let wiring = Wiring::new(document);
    let describe = |(device, port, _): (&str, &str, &str), suffix: &str| {
        format!("{device} {port}").trim().to_owned() + suffix
    };
    for l in document.links.iter() {
        let a = end(document, &l.source_id, l.source_iface_id.as_ref(), &l.source_interface);
        let b = end(document, &l.target_id, l.target_iface_id.as_ref(), &l.target_interface);
        let on = [
            onward(&wiring, &l.source_id, l.source_iface_id.as_ref(), &l.target_id),
            onward(&wiring, &l.target_id, l.target_iface_id.as_ref(), &l.source_id),
        ];
        for (id, iface, own, other, on) in [
            (&l.source_id, &l.source_iface_id, a, b, &on[1]),
            (&l.target_id, &l.target_iface_id, b, a, &on[0]),
        ] {
            let key = match iface.as_ref().filter(|i| {
                document.devices.get(id.as_str()).is_some_and(|d| d.interface(i.as_str()).is_some())
            }) {
                Some(iface) => format!("id:{iface}"),
                None if own.1.is_empty() => continue,
                None => format!("name:{}", own.1.to_lowercase()),
            };
            far.entry((id.as_str(), key)).or_default().push(describe(other, on));
        }
    }
    for c in document.rack_cables.iter() {
        let is_power = facts(document, c).is_some_and(|f| f.family() == Family::Power);
        let what = if is_power { " (power cord)" } else { " (cable)" };
        for (near, other) in [(&c.a_end, &c.b_end), (&c.b_end, &c.a_end)] {
            let text = describe(end(document, &other.device_id, Some(&other.iface_id), &None), what);
            far.entry((near.device_id.as_str(), format!("id:{}", near.iface_id))).or_default().push(text);
        }
    }
    devices.sort_by(|a, b| natural(&a.name, &b.name));
    let mut section = Section::new("Port map");
    section.intro = "Every port on each device, and what it connects to.".into();
    if devices.len() > MOST_PORT_MAPS {
        section.paragraphs.push(format!(
            "This lists the first {MOST_PORT_MAPS} of {} devices with ports. The CSV exports have them all.",
            devices.len()
        ));
    }
    section.sections = devices
        .into_iter()
        .take(MOST_PORT_MAPS)
        .map(|d| {
            let in_use = |p: &nexmap_model::Interface| {
                [format!("id:{}", p.id), format!("name:{}", p.name.to_lowercase())]
                    .into_iter()
                    .filter_map(|k| far.get(&(d.id.as_str(), k)))
                    .flatten()
                    .cloned()
                    .collect::<Vec<_>>()
            };
            let (used, all) = d.count_ports(|p| !in_use(p).is_empty());
            // Only where somebody has said: most designs do not go this far.
            let said = |text: &Option<String>| text.as_deref().is_some_and(|t| !t.trim().is_empty());
            let connectors = d.interfaces.iter().any(|p| said(&p.kind) || said(&p.module));
            let rows = d
                .interfaces
                .iter()
                .map(|p| {
                    let far = in_use(p);
                    let mut row = vec![
                        p.name.clone(),
                        own(&p.speed),
                        p.vlan.map_or(String::new(), |v| v.to_string()),
                        own(&p.ip),
                        far.join("; "),
                    ];
                    if connectors {
                        let module = p.module.as_deref().unwrap_or_default();
                        let module = Module::find(module).map_or(module, |m| m.name).to_owned();
                        row.splice(1..1, [own(&p.kind), module]);
                    }
                    row
                })
                .collect();
            let titles: &[&str] = match connectors {
                true => &["Port", "Connector", "Module", "Speed", "VLAN", "Address", "Connected to"],
                false => &["Port", "Speed", "VLAN", "Address", "Connected to"],
            };
            Section {
                table: Table::new(titles, rows),
                intro: format!("{used} of {} connected.", plural(all, "port")),
                ..Section::new(display_name(d))
            }
        })
        .collect();
    Some(section)
}

/// Cables from one area to others that are worth naming in a document.
const MOST_RUNS: usize = 40;

fn racks(document: &Document) -> Option<Section> {
    if document.racks.is_empty() {
        return None;
    }
    let fleet = Fleet::new(document);
    let one = |rack: &Rack| {
        let mut gear = fleet.gear_in(rack.id.as_str()).to_vec();
        let budget = rack_budget(rack, &gear);
        let mut section = Section::new(&rack.name);
        section.intro = format!(
            "{} of {} units in use. {}. {}.",
            budget.used,
            budget.height,
            mounting::describe(rack),
            mounting::standing(rack)
        );
        let limit = |most: Option<f64>, unit: fn(f64) -> String| {
            most.map_or(String::new(), |m| format!(" of {}", unit(m)))
        };
        if budget.watts > 0. {
            section.bullets.push(format!(
                "Power: {}{}",
                kilowatts(budget.watts),
                limit(budget.max_watts, kilowatts)
            ));
        }
        if budget.weight_kg > 0. {
            section.bullets.push(format!(
                "Weight: {}{}",
                kilos(budget.weight_kg),
                limit(budget.max_weight_kg, kilos)
            ));
        }
        if gear.is_empty() {
            section.paragraphs.push("Nothing is mounted in this rack.".into());
            return section;
        }
        // Top first, as an elevation reads, with rail gear after the rest.
        let slot = |d: &Device| nexmap_rack::placement::Slot::of(d);
        gear.sort_by(|a, b| {
            let rank = |d: &Device| (slot(d).fixing == nexmap_rack::placement::Fixing::Rail, -slot(d).top());
            rank(a).cmp(&rank(b)).then_with(|| natural(&a.name, &b.name))
        });
        let rows = gear
            .into_iter()
            .map(|d| {
                let slot = slot(d);
                vec![
                    slot.units(),
                    display_name(d).to_owned(),
                    kind_label(d).to_owned(),
                    slot.describe().split(" · ").skip(1).collect::<Vec<_>>().join(", "),
                ]
            })
            .collect();
        section.table = Table::new(&["Unit", "Device", "Type", "Position"], rows);
        section
    };
    let intro = "Highest unit first, as a rack drawing reads.".to_owned();
    if fleet.areas().is_empty() {
        let sections = fleet.racks().iter().copied().map(one).collect();
        return Some(Section { intro, sections, ..Section::new("Racks") });
    }
    let rows = areas::area_rows(document);
    let kg = |n: f64| if n > 0. { kilos(n) } else { String::new() };
    let table = rows
        .iter()
        .map(|r| {
            vec![
                r.name.clone(),
                r.within.clone(),
                r.racks.len().to_string(),
                format!("{} of {}", r.used, r.height),
                if r.watts > 0. { kilowatts(r.watts) } else { String::new() },
                kg(r.weight_kg),
                r.runs.to_string(),
                r.beside.to_string(),
            ]
        })
        .collect();
    let sections = fleet
        .areas()
        .iter()
        .zip(&rows)
        .map(|(area, row)| {
            let mut section = Section::new(&row.name);
            section.intro = row.within.clone();
            section.paragraphs.extend(filled(Some(&row.note)).map(str::to_owned));
            let runs = areas::cables_between(
                document,
                Scope::Area(area.place.as_ref().map(Id::as_str)),
                LengthUnit::default(),
            );
            section.bullets.extend(runs.iter().take(MOST_RUNS).map(|r| {
                let label = if r.label.is_empty() { String::new() } else { format!("{}: ", r.label) };
                // A phone is in no rack.
                let there = [r.to_rack.as_str(), &r.to_area].into_iter().filter(|w| !w.is_empty());
                let there = there.collect::<Vec<_>>().join(", ");
                format!("{label}{} ({}) to {} ({there})", r.from, r.from_rack, r.to)
            }));
            if runs.len() > MOST_RUNS {
                let more = runs.len() - MOST_RUNS;
                section.bullets.push(format!("{more} more. The cable list has them all."));
            }
            section.sections = fleet.racks()[area.racks.clone()].iter().copied().map(one).collect();
            section
        })
        .collect();
    Some(Section {
        intro,
        paragraphs: nexmap_plan::places::racks_elsewhere(document).into_iter().collect(),
        table: Table::new(
            &[
                "Room",
                "In",
                "Racks",
                "Units in use",
                "Power",
                "Weight",
                "Cables to other rooms",
                "Cables to devices outside the racks",
            ],
            table,
        ),
        sections,
        ..Section::new("Racks")
    })
}

/// Phones, access points and the like that may stay without power.
fn cable_power(document: &Document) -> Option<Section> {
    let bullets = nexmap_rack::poe::sentences(document, |_| true);
    (!bullets.is_empty()).then(|| Section { bullets, ..Section::new("Power over the network cable") })
}

fn review(document: &Document, mut findings: Vec<nexmap_engine::Issue>) -> Section {
    let mut section = Section::new("Validation findings");
    if findings.is_empty() {
        section.paragraphs.push("Nothing to review.".into());
        return section;
    }
    let name = |id: &Id| {
        let id = id.as_str();
        let device = |id: &Id| document.devices.get(id.as_str()).map(|d| display_name(d).to_owned());
        document
            .devices
            .get(id)
            .map(|d| display_name(d).to_owned())
            .or_else(|| {
                document.subnets.get(id).map(|s| filled(s.name.as_deref()).unwrap_or(&s.cidr).to_owned())
            })
            .or_else(|| document.vlans.get(id).map(|v| format!("VLAN {}", v.vlan_id)))
            .or_else(|| document.racks.get(id).map(|r| r.name.clone()))
            .or_else(|| {
                let l = document.links.get(id)?;
                Some(match filled(l.name.as_deref()) {
                    Some(name) => name.to_owned(),
                    None => format!("{} to {}", device(&l.source_id)?, device(&l.target_id)?),
                })
            })
    };
    let rank = |s: Severity| match s {
        Severity::Error => 0,
        Severity::Warning => 1,
        _ => 2,
    };
    findings.sort_by_key(|i| rank(i.severity()));
    section.intro = format!("{}, most serious first.", plural(findings.len(), "finding"));
    let rows = findings
        .iter()
        .map(|i| {
            let level = ["Error", "Warning", "Note"][rank(i.severity())];
            let mut objects: Vec<String> = i.objects.iter().take(12).filter_map(name).collect();
            if i.objects.len() > 12 {
                objects.push(format!("{} more", i.objects.len() - 12));
            }
            vec![level.to_owned(), i.message.clone(), objects.join(", ")]
        })
        .collect();
    section.table = Table::new(&["Severity", "Finding", "About"], rows);
    section
}

fn declared(document: &Document) -> Option<Section> {
    let report = rules::report(document);
    if report.is_empty() {
        return None;
    }
    let rows = report
        .iter()
        .map(|e| {
            let offenders = e.offenders.iter().map(|o| format!("{}: {}", o.name, o.reason));
            let detail: Vec<String> =
                Some(e.detail.clone()).filter(|d| !d.is_empty()).into_iter().chain(offenders).collect();
            vec![e.label.clone(), e.status.label().to_owned(), detail.join("; ")]
        })
        .collect();
    let broken = report.iter().any(|e| e.status == Status::Broken);
    Some(Section {
        intro: format!(
            "{}{}",
            rules::verdict(&report),
            if broken { ". Details say what to fix." } else { "." }
        ),
        table: Table::new(&["Rule", "Status", "Detail"], rows),
        ..Section::new("Declared rules")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::office;

    fn find<'a>(o: &'a Outline, id: &str) -> &'a Section {
        fn seek<'a>(sections: &'a [Section], id: &str) -> Option<&'a Section> {
            sections.iter().find_map(|s| if s.id == id { Some(s) } else { seek(&s.sections, id) })
        }
        seek(&o.sections, id).unwrap()
    }

    #[test]
    fn names_sort_as_people_expect() {
        let mut names = ["sw-10", "SW-2", "sw-1", "ap", "sw-02b"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["ap", "sw-1", "SW-2", "sw-02b", "sw-10"]);
    }

    #[test]
    fn an_office_is_described_in_full() {
        let o = outline(&office(), "2026-03-14");
        let titles: Vec<&str> = o.sections.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Summary",
                "Health and risks",
                "Device inventory",
                "IP plan",
                "VLANs",
                "Connections",
                "Port map",
                "Racks",
                "Validation findings",
                "Declared rules",
                "Notes"
            ]
        );
        assert!(o.sections[0].paragraphs[0].contains("across 2 sites"));
        let servers = find(&o, "servers-10-20-40-0-26").table.as_ref().unwrap();
        assert_eq!(servers.rows[0], ["10.20.40.10", "app-01", "Management"]);
        let plan = find(&o, "ip-plan").table.as_ref().unwrap();
        assert_eq!(plan.rows[3][..3], ["Servers", "10.20.40.0/26", "10.20.40.1"]);
        assert_eq!(plan.rows[3][4..], ["62", "4", "58", "6%"]);
        let ports = find(&o, "acc-01").table.as_ref().unwrap();
        assert_eq!(ports.rows[24][4], "core-01 Twe1/0/2; core-01 Twe1/0/2 (cable)");
        assert_eq!(find(&o, "cr1-a").table.as_ref().unwrap().rows[0][..2], ["U22", "pp-a"]);
    }

    #[test]
    fn only_what_stands_there_is_called_built() {
        let mut d = office();
        let ids: Vec<Id> = d.devices.ids().cloned().collect();
        let all = |d: &mut Document, status: Lifecycle| {
            ids.iter().for_each(|id| {
                d.devices.update(id.as_str(), |x| x.status = Some(status.clone()));
            });
        };
        all(&mut d, Lifecycle::Active);
        let subtitle = |d: &Document| outline(d, "2026-03-14").subtitle;
        assert!(subtitle(&d).starts_with("As-built network document, "));
        d.devices.update(ids[0].as_str(), |x| x.status = Some(Lifecycle::Planned));
        assert!(subtitle(&d).starts_with("Document of a network with 1 device still planned, "));
        all(&mut d, Lifecycle::Planned);
        assert!(subtitle(&d).starts_with("Document of a planned network, "));
    }

    #[test]
    fn a_line_to_a_panel_is_followed_to_the_switch() {
        let mut d = office();
        let panel = d.devices.get("pp-a").unwrap().clone();
        let wiring = Wiring::new(&d);
        let far = |p: &nexmap_model::Interface| {
            let (far, port) =
                wiring.leads_on(&PortRef { device_id: panel.id.clone(), iface_id: p.id.clone() })?;
            Some((p.clone(), format!("{} {}", display_name(far), port.name)))
        };
        let (jack, on) = panel.interfaces.iter().find_map(far).unwrap();
        let phone = crate::testing::device(&d, "phone", DeviceType::IpPhone, 0., 0.);
        let link = nexmap_model::Link::new(phone.id.clone(), panel.id.clone(), phone.layer_id.clone());
        d.devices.insert(phone);
        d.links.insert(nexmap_model::Link { target_iface_id: Some(jack.id.clone()), ..link });
        let o = outline(&d, "2026-03-14");
        let rows = &find(&o, "connections").table.as_ref().unwrap().rows;
        let row = rows.iter().find(|r| r[2] == display_name(&panel)).unwrap();
        assert_eq!(row[3], format!("{}, on to {on}", jack.name));
    }

    #[test]
    fn ids_are_unique_and_an_empty_design_says_so() {
        let mut d = office();
        for i in 0..3 {
            let id = format!("x{i}");
            let mut device = crate::testing::device(&d, &id, DeviceType::Switch, 0., 0.);
            device.name = "Racks".into();
            device.interfaces = vec![crate::testing::port("p", "1")];
            d.devices.insert(device);
        }
        let mut ids = Vec::new();
        let o = outline(&d, "2026-03-14");
        o.sections
            .iter()
            .for_each(|s| ids.extend(std::iter::once(&s.id).chain(s.sections.iter().map(|s| &s.id))));
        assert_eq!(ids.len(), ids.iter().collect::<HashSet<_>>().len());
        let empty = outline(&Document::new(""), "2026-03-14");
        assert_eq!((empty.title.as_str(), empty.sections.len()), ("Untitled project", 1));
    }

    #[test]
    fn a_phone_that_may_stay_dark_is_in_the_document() {
        use nexmap_model::{Interface, PortRef, RackCable};
        let mut d = Document::new("x");
        let layer = d.layers.at(0).unwrap().id.clone();
        for (id, kind) in [("sw", DeviceType::Switch), ("p", DeviceType::IpPhone)] {
            let port = Interface { id: id.into(), kind: Some("RJ45 no PoE".into()), ..Interface::new("1") };
            d.devices.insert(Device {
                id: id.into(),
                name: id.into(),
                interfaces: vec![port],
                ..Device::new(kind, 0., 0., layer.clone())
            });
        }
        let at = |id: &str| PortRef { device_id: id.into(), iface_id: id.into() };
        d.rack_cables.insert(RackCable::new(at("sw"), at("p"), "#059669"));
        let o = outline(&d, "2026-12-31");
        let section = find(&o, "power-over-the-network-cable");
        assert!(section.bullets[0].starts_with("p gets no power from sw"), "{:?}", section.bullets);
    }
}
