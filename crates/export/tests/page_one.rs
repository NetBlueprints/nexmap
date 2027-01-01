//! The first page of the documentation against each device of a design asked about by itself: with racks,
//! cables, panels, supplies with two cords, other places to run in, and needs that one of several meets.

#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, HashSet};

use nexmap_export::{
    document::{Section, outline},
    onesheet::{Facts, Stops, Tolls},
};
use nexmap_model::*;
use nexmap_running::plan::{Ask, Design, Key};

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % sides.max(1)
    }
}

fn place(dice: &mut Dice) -> Document {
    let mut doc = Document::new("Site");
    use DeviceType::{AccessPoint, Cloud, EndUser, Firewall, IpPhone, Isp, Nas, Router, Server, Switch, Ups};
    let layer = doc.layers.at(0).unwrap().id.clone();
    doc.racks.insert(Rack { id: "rack".into(), ..Rack::new("Rack", 42) });
    let kinds =
        [Switch, Switch, Server, Server, Firewall, Router, AccessPoint, IpPhone, Nas, EndUser, Isp, Cloud];
    let most = if dice.roll(2) == 0 { 2 } else { 9 };
    let count = 2 + dice.roll(most);
    let mut ids: Vec<Id> = Vec::new();
    for n in 0..count {
        let kind = kinds[dice.roll(kinds.len())].clone();
        let is_mounted = matches!(kind, Switch | Server | Firewall | Router | Nas) && dice.roll(2) == 0;
        let id: Id = format!("d{n}").into();
        let port = |i| Interface { id: format!("d{n}-{i}").into(), ..Interface::new(format!("{i}")) };
        doc.devices.insert(Device {
            id: id.clone(),
            name: format!("Dev {n}"),
            interfaces: (0..8).map(port).collect(),
            rack_id: is_mounted.then(|| "rack".into()),
            ru: is_mounted.then_some(1 + n as i32),
            ru_span: Some(1),
            status: [
                None,
                None,
                Some(Lifecycle::Active),
                Some(Lifecycle::Planned),
                Some(Lifecycle::Decommissioned),
            ][if dice.roll(6) == 0 { 2 + dice.roll(3) } else { dice.roll(2) }]
            .clone(),
            ..Device::new(kind, 100. * n as f64, 0., layer.clone())
        });
        ids.push(id);
    }
    // Power: a UPS or two, and a strip.
    let mut sources: Vec<Id> = Vec::new();
    for n in 0..dice.roll(3) {
        let id: Id = format!("u{n}").into();
        doc.devices.insert(Device {
            id: id.clone(),
            name: format!("Ups {n}"),
            ..Device::new(Ups, 0., 300., layer.clone())
        });
        sources.push(id);
    }
    for id in &ids {
        for _ in 0..dice.roll(3) {
            let source =
                (!sources.is_empty() && dice.roll(4) > 0).then(|| sources[dice.roll(sources.len())].clone());
            doc.plugs.insert(Plug::new(id.clone(), source));
        }
    }
    let mut used: BTreeMap<usize, usize> = BTreeMap::new();
    for n in 0..dice.roll(count + 3) {
        let (a, b) = (dice.roll(count), dice.roll(count));
        if a == b {
            continue;
        }
        let way = dice.roll(3);
        if way != 1 {
            doc.links.insert(Link::new(ids[a].clone(), ids[b].clone(), layer.clone()));
        }
        if way != 0 {
            let mut end = |d: usize| {
                let port = used.entry(d).or_default();
                *port += 1;
                PortRef { device_id: ids[d].clone(), iface_id: format!("d{d}-{}", *port - 1).into() }
            };
            let (a, b) = (end(a), end(b));
            let fits = |p: &PortRef| {
                doc.devices.get(p.device_id.as_str()).unwrap().interface(p.iface_id.as_str()).is_some()
            };
            if fits(&a) && fits(&b) {
                doc.rack_cables
                    .insert(RackCable { id: format!("c{n}").into(), ..RackCable::new(a, b, "#000") });
            }
        }
    }
    let services = if dice.roll(3) == 0 { 0 } else { dice.roll(9) };
    for n in 0..services {
        let needs = (0..dice.roll(3)).filter(|_| n > 0).map(|_| {
            let any: Vec<Target> = (0..1 + dice.roll(2))
                .map(|_| Target::service(format!("s{}", dice.roll(services)).into()))
                .collect();
            Need { optional: (dice.roll(4) == 0).then_some(true), ..Need::new(any) }
        });
        let needs = needs.collect();
        let runs_on =
            (0..dice.roll(3)).map(|_| Target::device(ids[dice.roll(count)].clone())).collect::<Vec<_>>();
        doc.services.insert(Service {
            id: format!("s{n}").into(),
            runs_on_named: (runs_on.is_empty() && dice.roll(2) == 0).then(|| "somewhere".into()),
            runs_on,
            needs,
            ..Service::new(format!("Service {n}"))
        });
    }
    for n in 0..dice.roll(3) {
        if services == 0 {
            break;
        }
        let need = Need::new(vec![Target::service(format!("s{}", dice.roll(services)).into())]);
        doc.people.insert(Person { needs: vec![need], ..Person::new(format!("P{n}"), PersonKind::Person) });
    }
    doc
}

fn section<'a>(all: &'a [Section], title: &str) -> Option<&'a Section> {
    all.iter().find_map(|s| if s.title == title { Some(s) } else { section(&s.sections, title) })
}

#[test]
fn every_device_that_takes_others_with_it_is_on_page_one() {
    let (mut seen, mut calm) = (0, 0);
    for seed in 1..3000_u64 {
        let dice = &mut Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let doc = place(dice);
        let made = outline(&doc, "2027-01-01");
        let health = section(&made.sections, "Health and risks").unwrap();
        let summary = section(&made.sections, "Summary").unwrap().paragraphs.join(" ");
        let design = Design::new(&doc);
        let mut any = false;
        let mut most = 0;
        for device in doc.devices.iter() {
            let key = Key::Device(device.id.clone());
            let Some(at) = design.things.iter().position(|t| t.key == key) else { continue };
            if design.is_off(at) || nexmap_engine::health::is_outside(&device.device_type) {
                continue;
            }
            let ask = Ask::new(&design, &[key]).unwrap();
            // Counted by when each of them ends, and not by what the app adds up.
            let services = design.things.iter().enumerate().filter(|(i, t)| {
                matches!(t.key, Key::Service(_))
                    && *i != at
                    && !design.is_off(*i)
                    && ask.end_in_use(&design, *i).is_finite()
            });
            let services = services.count();
            let devices = design.things.iter().enumerate().filter(|(i, t)| {
                matches!(t.key, Key::Device(_))
                    && *i != at
                    && !design.is_off(*i)
                    && ask.end_in_use(&design, *i).is_finite()
            });
            let devices = devices.count();
            if services + devices < 2 {
                continue;
            }
            any = true;
            most = most.max(services);
            let table = health
                .table
                .as_ref()
                .unwrap_or_else(|| panic!("seed {seed}: {} takes {services} and {devices}", device.name));
            let row = table.rows.iter().find(|r| r[0] == device.name);
            let row = row.unwrap_or_else(|| panic!("seed {seed}: {} is missing", device.name));
            let cell = |title: &str| {
                let at = table.columns.iter().position(|c| c == title);
                at.map_or(0, |at| row[at].split([' ', ',']).next().unwrap().parse::<usize>().unwrap())
            };
            assert_eq!(cell("Services that stop"), services, "seed {seed}: {row:?}");
            assert!(cell("Devices that stop or are cut off") >= devices, "seed {seed}: {row:?} {devices}");
        }
        if any {
            seen += 1;
            for denied in ["No single point", "No one device", "Nothing takes", "not known yet"] {
                assert!(
                    !summary.contains(denied) && !health.intro.contains(denied),
                    "seed {seed}: {summary}"
                );
            }
            let score = health.figures.iter().find(|f| f.1 == "Topology score");
            assert!(score.is_none_or(|s| s.0 != "100 / 100"), "seed {seed}");
            if most > 0 {
                let verb = if most == 1 { "stops" } else { "stop" };
                let services = if most == 1 { "service" } else { "services" };
                assert!(
                    summary.contains(&format!("{most} {services} {verb} with it.")),
                    "seed {seed}: {most} {summary}"
                );
            }
        } else if !health.intro.contains("not known yet") {
            calm += 1;
        }
    }
    assert!(seen > 1000 && calm > 50, "{seen} {calm}");
}

/// Four services on a machine that nobody has named yet, as a pasted table leaves them. Lifelines says of
/// each device that it is not known whether they go on, so page one cannot say that nothing happens.
#[test]
fn where_it_is_not_known_what_runs_on_a_device_page_one_says_so() {
    let mut doc = Document::new("Office");
    let layer = doc.layers.at(0).unwrap().id.clone();
    for (name, kind) in [("Switch", DeviceType::Switch), ("SRV-01", DeviceType::Server)] {
        doc.devices.insert(Device {
            id: name.into(),
            name: name.into(),
            ..Device::new(kind, 0., 0., layer.clone())
        });
    }
    doc.links.insert(Link::new("Switch".into(), "SRV-01".into(), layer));
    for name in ["Directory", "DNS", "Files", "Mail"] {
        let mut own = Service { id: name.into(), runs_on_named: Some("SRV-09".into()), ..Service::new(name) };
        if name != "Directory" {
            own.needs = vec![Need::new(vec![Target::service("Directory".into())])];
        }
        doc.services.insert(own);
    }
    let design = Design::new(&doc);
    let ask = Ask::new(&design, &[Key::Device("SRV-01".into())]).unwrap();
    assert!(ask.open_words(&design).is_some(), "Lifelines says that it is not known");
    let made = outline(&doc, "2027-01-01");
    let summary = section(&made.sections, "Summary").unwrap().paragraphs.join(" ");
    for denied in ["No device of yours", "No single point", "Nothing takes"] {
        assert!(!summary.contains(denied) || summary.contains("not known"), "{summary}");
    }
}

/// A switch that feeds ports of a panel and wall sockets. With nothing behind them that is said, and with
/// desks behind them the switch takes those with it.
#[test]
fn what_is_behind_open_ends_is_said_to_be_open() {
    let mut doc = Document::new("Office");
    let layer = doc.layers.at(0).unwrap().id.clone();
    let port = |id: String| Interface {
        kind: Some("RJ45".into()),
        ..Interface { id: id.as_str().into(), ..Interface::new(id) }
    };
    let mut add = |name: &str, kind: DeviceType, ports: Vec<Interface>| {
        doc.devices.insert(Device {
            id: name.into(),
            name: name.into(),
            interfaces: ports,
            ..Device::new(kind, 0., 0., layer.clone())
        });
    };
    add("Switch", DeviceType::Switch, (0..9).map(|i| port(format!("s{i}"))).collect());
    let through = |(a, b): (String, String)| {
        [
            Interface { through_to: Some(b.as_str().into()), ..port(a.clone()) },
            Interface { through_to: Some(a.as_str().into()), ..port(b) },
        ]
    };
    add(
        "Panel",
        DeviceType::PatchPanel,
        (0..9).flat_map(|i| through((format!("f{i}"), format!("b{i}")))).collect(),
    );
    for i in 0..3 {
        add(&format!("Desk {i}"), DeviceType::EndUser, vec![port(format!("d{i}"))]);
    }
    let end =
        |device: &str, port: String| PortRef { device_id: device.into(), iface_id: port.as_str().into() };
    for i in 0..3 {
        doc.rack_cables.insert(RackCable::new(
            end("Switch", format!("s{i}")),
            end("Panel", format!("f{i}")),
            "#000",
        ));
    }
    let read = |doc: &Document| {
        let made = outline(doc, "2027-01-01");
        let health = section(&made.sections, "Health and risks").unwrap();
        (
            section(&made.sections, "Summary").unwrap().paragraphs.join(" "),
            health.figures[0].0.clone(),
            health.bullets.join(" "),
        )
    };
    let (summary, points, more) = read(&doc);
    let open = "What is behind 3 ports of Panel is not written down.";
    assert!(summary.contains(open) && summary.contains("as far as is written down"), "{summary}");
    assert_eq!((points.as_str(), more.contains(open)), ("None known", true));

    for i in 0..3 {
        doc.rack_cables.insert(RackCable::new(
            end("Panel", format!("b{i}")),
            end(&format!("Desk {i}"), format!("d{i}")),
            "#000",
        ));
    }
    let (summary, points, more) = read(&doc);
    assert!(summary.contains("1 single point of failure."), "{summary}");
    assert!(points == "1" && !more.contains("not written down"), "{points} {more}");
}

/// Three phones hang on a switch by cable and the switch on a UPS, and two of the phones are only
/// planned. Both rows count by one rule, and it is said.
#[test]
fn planned_gear_counts_for_a_switch_and_for_its_power_alike() {
    let mut doc = Document::new("Site");
    let layer = doc.layers.at(0).unwrap().id.clone();
    let mut add = |id: &str, kind: DeviceType, status: Option<Lifecycle>| {
        let device =
            Device { id: id.into(), name: id.into(), status, ..Device::new(kind, 0., 0., layer.clone()) };
        doc.devices.insert(device);
    };
    add("Line", DeviceType::Isp, None);
    add("Ups", DeviceType::Ups, None);
    add("Switch", DeviceType::Switch, None);
    for (i, status) in [None, Some(Lifecycle::Planned), Some(Lifecycle::Planned)].into_iter().enumerate() {
        add(&format!("Phone {i}"), DeviceType::IpPhone, status);
    }
    doc.plugs.insert(Plug::new("Switch".into(), Some("Ups".into())));
    for far in ["Line", "Phone 0", "Phone 1", "Phone 2"] {
        doc.links.insert(Link::new("Switch".into(), far.into(), layer.clone()));
    }
    let all = outline(&doc, "2026-01-02").sections;
    let health = section(&all, "Health and risks").unwrap();
    let rows = &health.table.as_ref().unwrap().rows;
    let of = |name: &str| rows.iter().find(|r| r[0] == name).unwrap().last().unwrap().clone();
    assert_eq!((of("Switch").as_str(), of("Ups").as_str()), ("3", "4"), "{rows:?}");
    assert!(health.bullets.iter().any(|b| b.starts_with("2 planned devices count here as well.")));
}

/// Whoever starts a site again with the printed order in hand has to see what is not in it.
#[test]
fn the_order_after_a_power_cut_names_the_services_that_it_leaves_out() {
    let mut doc = Document::new("Site");
    let layer = doc.layers.at(0).unwrap().id.clone();
    doc.devices.insert(Device {
        id: "srv".into(),
        name: "SRV-01".into(),
        ..Device::new(DeviceType::Server, 0., 0., layer)
    });
    let on = |id: &str, name: &str| Service {
        id: id.into(),
        runs_on: vec![Target::device("srv".into())],
        ..Service::new(name)
    };
    doc.services.insert(on("dns", "Names"));
    let words = |doc: &Document| {
        let all = outline(doc, "2027-01-01");
        section(&all.sections, "After a power cut").unwrap().intro.clone()
    };
    let intro = words(&doc);
    assert!(!intro.contains("Not in this order"), "{intro}");
    doc.services.insert(Service {
        id: "shop".into(),
        runs_on_named: Some("vm-7".into()),
        ..Service::new("Shop")
    });
    doc.services.insert(Service {
        id: "till".into(),
        needs: vec![Need::new(vec![Target::service("shop".into())])],
        ..on("till", "Till")
    });
    let intro = words(&doc);
    assert!(intro.contains("Not in this order, as it is not known whether it stops: Shop."), "{intro}");
    doc.services.insert(Service {
        id: "wiki".into(),
        name: "Wiki".into(),
        ..doc.services.get("shop").unwrap().clone()
    });
    let intro = words(&doc);
    assert!(intro.contains("as it is not known whether they stop: Shop and Wiki."), "{intro}");
}

fn just_switches() -> Document {
    let mut doc = Document::new("Office");
    let layer = doc.layers.at(0).unwrap().id.clone();
    for id in ["East", "West"] {
        doc.devices.insert(Device {
            id: id.into(),
            name: id.into(),
            ..Device::new(DeviceType::Switch, 0., 0., layer.clone())
        });
    }
    doc.links.insert(Link::new("East".into(), "West".into(), layer));
    doc.services.insert(Service { runs_on_named: Some("missing".into()), ..Service::new("Files") });
    doc
}

#[test]
fn an_unplaced_service_is_open_before_the_first_server_is_drawn() {
    let all = outline(&just_switches(), "2027-01-01").sections;
    let health = section(&all, "Health and risks").unwrap();
    assert!(!health.figures.iter().any(|(n, _)| n == "100 / 100"), "{:?}", health.figures);
    assert!(health.bullets.join(" ").contains("Files"));
}

#[test]
fn the_start_order_says_what_has_no_place_even_before_a_server_is_drawn() {
    let all = outline(&just_switches(), "2027-01-01").sections;
    let list = section(&all, "After a power cut").unwrap();
    assert!(list.intro.contains("Files"), "{}", list.intro);
}

#[test]
fn page_one_does_not_forget_an_open_service_beside_a_known_risk() {
    let mut doc = just_switches();
    let layer = doc.layers.at(0).unwrap().id.clone();
    for id in ["One", "Two"] {
        doc.devices.insert(Device {
            id: id.into(),
            name: id.into(),
            ..Device::new(DeviceType::Server, 0., 0., layer.clone())
        });
        doc.links.insert(Link::new("East".into(), id.into(), layer.clone()));
    }
    let all = outline(&doc, "2027-01-01").sections;
    let words = section(&all, "Summary").unwrap().paragraphs.join(" ");
    assert!(section(&all, "Health and risks").unwrap().bullets.join(" ").contains("Files"));
    assert!(words.contains("not known"), "{words}");
}

#[test]
fn a_planned_ups_in_the_list_is_said_to_be_planned() {
    let mut doc = Document::new("Office");
    let layer = doc.layers.at(0).unwrap().id.clone();
    for (id, kind) in [("Backup", DeviceType::Ups), ("One", DeviceType::Server), ("Two", DeviceType::Server)]
    {
        let planned = id == "Backup";
        doc.devices.insert(Device {
            id: id.into(),
            name: id.into(),
            status: planned.then_some(Lifecycle::Planned),
            ..Device::new(kind, 0., 0., layer.clone())
        });
        if !planned {
            doc.plugs.insert(Plug::new(id.into(), Some("Backup".into())));
        }
    }
    let all = outline(&doc, "2027-01-01").sections;
    let health = section(&all, "Health and risks").unwrap();
    assert!(health.table.as_ref().unwrap().rows.iter().any(|r| r[0] == "Backup" && r.last().unwrap() == "2"));
    assert!(health.bullets.join(" ").contains("planned"), "{:?}", health.bullets);
}

#[test]
fn the_open_end_of_a_planned_network_is_open_too() {
    let mut doc = Document::new("Office");
    let layer = doc.layers.at(0).unwrap().id.clone();
    let end = |id: &str| PortRef { device_id: id.into(), iface_id: format!("{id}-1").into() };
    for (id, kind) in [
        ("East", DeviceType::Switch),
        ("West", DeviceType::Switch),
        ("Desk", DeviceType::from("wall-outlet")),
    ] {
        let port = Interface { id: end(id).iface_id, kind: Some("RJ45".into()), ..Interface::new("1") };
        doc.devices.insert(Device {
            id: id.into(),
            name: id.into(),
            interfaces: vec![port],
            status: Some(Lifecycle::Planned),
            ..Device::new(kind, 0., 0., layer.clone())
        });
    }
    doc.links.insert(Link::new("East".into(), "West".into(), layer));
    doc.rack_cables.insert(RackCable::new(end("East"), end("Desk"), "#000"));
    let words = |doc: &Document| {
        let all = outline(doc, "2027-01-01").sections;
        section(&all, "Health and risks").unwrap().bullets.join(" ")
    };
    let planned = words(&doc);
    for id in ["East", "West", "Desk"] {
        doc.devices.update(id, |d| d.status = None);
    }
    assert!(words(&doc).contains("wall socket"));
    assert!(planned.contains("wall socket"), "{planned}");
}

#[test]
fn only_switches_with_an_unplaced_service_agree_everywhere() {
    let doc = just_switches();
    let all = outline(&doc, "2027-01-01").sections;
    let summary = section(&all, "Summary").unwrap().paragraphs.join(" ");
    let health = section(&all, "Health and risks").unwrap();
    let order = section(&all, "After a power cut").unwrap();
    let expected =
        "Whether Files goes on when a device fails is not known: nobody has said where Files runs.";
    assert!(summary.contains("as far as is written down") && summary.contains(expected), "{summary}");
    assert_eq!(health.figures[0], ("Not known".into(), "Topology score".into()));
    assert_eq!(health.figures[1], ("None known".into(), "Single points of failure".into()));
    assert!(health.bullets.iter().any(|b| b == expected), "{:?}", health.bullets);
    assert!(
        order.intro.contains("Not in this order, as it is not known whether it stops: Files."),
        "{}",
        order.intro
    );
    let facts = Facts::read(&doc);
    let tolls = Tolls::new(&facts);
    assert_eq!(
        tolls.alone_words().as_deref(),
        Some("As far as is known, no single device takes more than one other with it.")
    );
    let stops = Stops::new(&facts, &[Key::Device("East".into())]).unwrap().words(&facts).1;
    assert!(stops.contains("One service has no place, so nothing can be said about it."), "{stops}");
    let design = Design::new(&doc);
    let ask = Ask::new(&design, &[Key::Device("East".into())]).unwrap();
    assert_eq!(
        ask.open_answer(&design),
        Some((1, "One service has no place, so nothing can be said about it.".into()))
    );
}

#[test]
fn a_design_with_a_server_keeps_an_open_service_when_only_a_switch_fails_and_is_calm_once_placed() {
    let mut doc = Document::new("Office");
    let layer = doc.layers.at(0).unwrap().id.clone();
    for (id, kind) in
        [("East", DeviceType::Switch), ("Backup", DeviceType::Ups), ("SRV-01", DeviceType::Server)]
    {
        doc.devices.insert(Device {
            id: id.into(),
            name: id.into(),
            ..Device::new(kind, 0., 0., layer.clone())
        });
    }
    doc.plugs.insert(Plug::new("SRV-01".into(), Some("Backup".into())));
    doc.links.insert(Link::new("East".into(), "SRV-01".into(), layer));
    doc.services.insert(Service { runs_on_named: Some("missing".into()), ..Service::new("Files") });

    let design = Design::new(&doc);
    let ask = Ask::new(&design, &[Key::Device("East".into())]).unwrap();
    assert_eq!(
        ask.open_answer(&design),
        Some((1, "One service has no place, so nothing can be said about it.".into()))
    );
    let all = outline(&doc, "2027-01-01").sections;
    let health = section(&all, "Health and risks").unwrap();
    assert_eq!(health.figures[0].0, "Not known");
    assert!(
        section(&all, "After a power cut").unwrap().intro.contains("whether it stops: Files."),
        "{}",
        section(&all, "After a power cut").unwrap().intro
    );
    let facts = Facts::read(&doc);
    assert_eq!(
        Tolls::new(&facts).alone_words().as_deref(),
        Some("As far as is known, no single device takes more than one other with it.")
    );

    let files = doc.services.iter().find(|s| s.name == "Files").unwrap().id.clone();
    doc.services.update(files.as_str(), |s| {
        s.runs_on = vec![Target::device("SRV-01".into())];
        s.runs_on_named = None;
    });
    let all = outline(&doc, "2027-01-01").sections;
    let summary = section(&all, "Summary").unwrap().paragraphs.join(" ");
    let health = section(&all, "Health and risks").unwrap();
    assert!(!summary.contains("not known") && !summary.contains("as far as is written down"), "{summary}");
    assert_eq!(health.figures[0].0, "100 / 100");
    assert_eq!(health.figures[1].0, "0");
    assert!(!section(&all, "After a power cut").unwrap().intro.contains("Not in this order"));
    let facts = Facts::read(&doc);
    assert_eq!(
        Tolls::new(&facts).alone_words().as_deref(),
        Some("No single device takes more than one other with it.")
    );
}

#[test]
fn everything_planned_with_an_unplaced_service_and_ups_says_both_everywhere() {
    let mut doc = just_switches();
    let layer = doc.layers.at(0).unwrap().id.clone();
    for (id, kind) in [("Backup", DeviceType::Ups), ("SRV-01", DeviceType::Server)] {
        doc.devices.insert(Device {
            id: id.into(),
            name: id.into(),
            ..Device::new(kind, 0., 0., layer.clone())
        });
    }
    doc.plugs.insert(Plug::new("SRV-01".into(), Some("Backup".into())));
    doc.links.insert(Link::new("East".into(), "SRV-01".into(), layer.clone()));
    doc.links.insert(Link::new("West".into(), "SRV-01".into(), layer));
    for id in doc.devices.ids().cloned().collect::<Vec<_>>() {
        doc.devices.update(id.as_str(), |d| d.status = Some(Lifecycle::Planned));
    }
    for id in doc.services.ids().cloned().collect::<Vec<_>>() {
        doc.services.update(id.as_str(), |s| s.status = Some(Lifecycle::Planned));
    }
    let all = outline(&doc, "2027-01-01").sections;
    let summary = section(&all, "Summary").unwrap().paragraphs.join(" ");
    let health = section(&all, "Health and risks").unwrap();
    assert!(summary.contains("Whether Files goes on when a device fails is not known"), "{summary}");
    assert_eq!(health.figures[0].0, "Not known");
    assert_eq!(health.figures[1].0, "None known");
    assert!(!health.bullets.iter().any(|b| b.contains("planned device")), "{:?}", health.bullets);
    assert!(section(&all, "After a power cut").unwrap().intro.contains("whether it stops: Files."));
    let facts = Facts::read(&doc);
    let tolls = Tolls::new(&facts);
    assert_eq!(
        tolls.planned.as_deref(),
        Some("No device here is in use yet. This is how it will be once all that is planned is built.")
    );
    assert_eq!(
        tolls.alone_words().as_deref(),
        Some("As far as is known, no single device takes anything else with it.")
    );
}

#[test]
fn deleting_a_services_machine_opens_every_output() {
    let mut doc = Document::new("Office");
    let layer = doc.layers.at(0).unwrap().id.clone();
    for (id, kind) in
        [("East", DeviceType::Switch), ("West", DeviceType::Switch), ("SRV-01", DeviceType::Server)]
    {
        doc.devices.insert(Device {
            id: id.into(),
            name: id.into(),
            ..Device::new(kind, 0., 0., layer.clone())
        });
    }
    doc.links.insert(Link::new("East".into(), "West".into(), layer.clone()));
    doc.links.insert(Link::new("East".into(), "SRV-01".into(), layer.clone()));
    doc.links.insert(Link::new("West".into(), "SRV-01".into(), layer));
    doc.services.insert(Service { runs_on: vec![Target::device("SRV-01".into())], ..Service::new("Files") });

    let before = outline(&doc, "2027-01-01").sections;
    assert_eq!(section(&before, "Health and risks").unwrap().figures[0].0, "100 / 100");
    assert!(!section(&before, "Summary").unwrap().paragraphs.join(" ").contains("not known"));

    doc.remove_devices(&HashSet::from(["SRV-01".into()]));

    let after = outline(&doc, "2027-01-01").sections;
    let summary = section(&after, "Summary").unwrap().paragraphs.join(" ");
    let health = section(&after, "Health and risks").unwrap();
    assert!(summary.contains("Whether Files goes on when a device fails is not known"), "{summary}");
    assert_eq!(health.figures[0].0, "Not known");
    assert_eq!(health.figures[1].0, "None known");
    assert!(section(&after, "After a power cut").unwrap().intro.contains("whether it stops: Files."));
    let facts = Facts::read(&doc);
    let tolls = Tolls::new(&facts);
    assert_eq!(
        tolls.alone_words().as_deref(),
        Some("As far as is known, no single device takes more than one other with it.")
    );
    let stops = Stops::new(&facts, &[Key::Device("East".into())]).unwrap().words(&facts).1;
    assert!(stops.contains("One service has no place, so nothing can be said about it."), "{stops}");
}

#[test]
fn a_design_with_no_services_at_all_stays_quiet_when_nothing_is_open() {
    let mut doc = just_switches();
    for id in doc.services.ids().cloned().collect::<Vec<_>>() {
        doc.services.remove(id.as_str());
    }
    let all = outline(&doc, "2027-01-01").sections;
    let summary = section(&all, "Summary").unwrap().paragraphs.join(" ");
    let health = section(&all, "Health and risks").unwrap();
    assert_eq!(
        summary,
        "2 devices. No device takes more than one other with it when it fails. Validation found nothing to review."
    );
    assert_eq!(health.figures[0].0, "100 / 100");
    assert_eq!(health.figures[1].0, "0");
    assert!(section(&all, "After a power cut").is_none());
    let facts = Facts::read(&doc);
    assert_eq!(
        Tolls::new(&facts).alone_words().as_deref(),
        Some("No single device takes more than one other with it.")
    );

    let layer = doc.layers.at(0).unwrap().id.clone();
    for id in ["One", "Two"] {
        doc.devices.insert(Device {
            id: id.into(),
            name: id.into(),
            ..Device::new(DeviceType::Server, 0., 0., layer.clone())
        });
        doc.links.insert(Link::new("East".into(), id.into(), layer.clone()));
    }
    let all = outline(&doc, "2027-01-01").sections;
    let summary = section(&all, "Summary").unwrap().paragraphs.join(" ");
    let health = section(&all, "Health and risks").unwrap();
    assert_eq!(summary, "4 devices. 1 single point of failure. Validation found nothing to review.");
    assert_ne!(health.figures[0].0, "Not known");
    assert_eq!(health.figures[1].0, "1");
    let tolls = Tolls::new(&Facts::read(&doc));
    assert_eq!(tolls.alone_words(), None);
    assert_eq!(tolls.all[0].open, 0);
}
