//! What stops, worked out from designs as people make them.

#![allow(clippy::unwrap_used)]

use std::{collections::HashSet, time::Instant};

use nexmap_model::*;
use nexmap_rack::{
    cabling::connect,
    catalogue::{gear, rack_kind},
    placement::mount_new,
};
use nexmap_running::{
    net::{Kind, Net, Upset},
    what_if::{Fate, what_if},
};

struct Made(Document);

impl Made {
    fn new() -> Self {
        Self(Document::new("Design"))
    }

    fn device(&mut self, kind: DeviceType, name: &str, watts: f64) -> Id {
        let layer = self.0.layers.at(0).unwrap().id.clone();
        let device = Device { name: name.into(), watts: Some(watts), ..Device::new(kind, 0., 0., layer) };
        let id = device.id.clone();
        self.0.devices.insert(device);
        id
    }

    fn strip(&mut self, name: &str) -> Id {
        let id = self.device(DeviceType::Ups, name, 0.);
        self.0.devices.update(id.as_str(), |d| d.look = Some("strip".into()));
        id
    }

    fn ups(&mut self, name: &str, watt_hours: f64) -> Id {
        let id = self.device(DeviceType::Ups, name, 0.);
        self.0.devices.update(id.as_str(), |d| d.battery_wh = Some(watt_hours));
        id
    }

    fn plug(&mut self, what: &Id, into: &Id) {
        self.0.plugs.insert(Plug::new(what.clone(), Some(into.clone())));
    }

    fn link(&mut self, a: &Id, b: &Id) {
        let layer = self.0.layers.at(0).unwrap().id.clone();
        self.0.links.insert(Link::new(a.clone(), b.clone(), layer));
    }

    fn service(&mut self, name: &str, on: &[&Target], needs: &[&[&Target]]) -> Target {
        let list = |targets: &[&Target]| targets.iter().map(|t| (*t).clone()).collect::<Vec<_>>();
        let made = Service {
            runs_on: list(on),
            needs: needs.iter().map(|any| Need::new(list(any))).collect(),
            ..Service::new(name)
        };
        let target = Target::service(made.id.clone());
        self.0.services.insert(made);
        target
    }

    fn person(&mut self, name: &str, at: &[&Id], needs: &[&Target]) {
        self.0.people.insert(Person {
            devices: at.iter().map(|id| (*id).clone()).collect(),
            needs: needs.iter().map(|t| Need::new([(*t).clone()])).collect(),
            ..Person::new(name, PersonKind::Person)
        });
    }

    fn net(&self) -> Net {
        Net::new(&self.0)
    }
}

fn on(id: &Id) -> Target {
    Target::device(id.clone())
}

fn broken(net: &Net, names: &[&str]) -> Upset {
    let broken: HashSet<usize> = names.iter().map(|n| net.named(n).unwrap()).collect();
    Upset { broken, ..Upset::default() }
}

/// Names of what stops when these do.
fn stops(net: &Net, names: &[&str]) -> Vec<String> {
    let outcome = what_if(net, &broken(net, names));
    outcome.stopped().into_iter().map(|n| net.nodes[n].name.clone()).collect()
}

#[test]
fn one_of_two_name_servers_is_enough() {
    let mut m = Made::new();
    let (switch, a, b, desk) = (
        m.device(DeviceType::Switch, "Switch", 20.),
        m.device(DeviceType::Server, "A", 50.),
        m.device(DeviceType::Server, "B", 50.),
        m.device(DeviceType::EndUser, "Desk", 50.),
    );
    for id in [&a, &b, &desk] {
        m.link(&switch, id);
    }
    let (first, second) = (m.service("DNS 1", &[&on(&a)], &[]), m.service("DNS 2", &[&on(&b)], &[]));
    m.service("Web", &[&on(&b)], &[&[&first, &second]]);
    let net = m.net();
    assert!(net.unclear.is_empty());
    assert_eq!(stops(&net, &["A"]), ["DNS 1"]);
    let outcome = what_if(&net, &broken(&net, &["A"]));
    assert_eq!(outcome.fates[net.named("Web").unwrap()], Fate::Less);
    // It stands on B itself, so the switch is not between it and the second one.
    assert_eq!(stops(&net, &["A", "Switch"]), ["DNS 1"]);
    assert_eq!(stops(&net, &["A", "DNS 2"]), ["DNS 1", "Web"]);
}

#[test]
fn a_need_may_take_two_of_three_and_one_may_be_done_without() {
    let mut m = Made::new();
    let host = m.device(DeviceType::Server, "Host", 50.);
    let nodes: Vec<Target> = (1..=3).map(|n| m.service(&format!("Node {n}"), &[&on(&host)], &[])).collect();
    m.service("Store", &[&on(&host)], &[&[&nodes[0], &nodes[1], &nodes[2]]]);
    m.service("Search", &[&on(&host)], &[&[&nodes[0]]]);
    let id = |m: &Made, name: &str| m.0.services.iter().find(|s| s.name == name).unwrap().id.clone();
    let (store, search) = (id(&m, "Store"), id(&m, "Search"));
    m.0.services.update(store.as_str(), |s| s.needs[0].at_least = Some(2));
    m.0.services.update(search.as_str(), |s| s.needs[0].optional = Some(true));
    let net = m.net();
    assert_eq!(stops(&net, &["Node 1"]), Vec::<String>::new());
    let outcome = what_if(&net, &broken(&net, &["Node 1"]));
    for name in ["Store", "Search"] {
        assert_eq!(outcome.fates[net.named(name).unwrap()], Fate::Less, "{name}");
    }
    assert_eq!(stops(&net, &["Node 1", "Node 2"]), ["Store"]);
    assert_eq!(outcome.words(&net), "Nothing else stops.");
}

#[test]
fn a_machine_that_can_move_does_and_takes_all_that_is_in_it() {
    let mut m = Made::new();
    let (a, b) = (m.device(DeviceType::Server, "A", 50.), m.device(DeviceType::Server, "B", 50.));
    let vm = m.service("VM", &[&on(&a), &on(&b)], &[]);
    let docker = m.service("Docker", &[&vm], &[]);
    let _ = m.service("Films", &[&docker], &[]);
    let net = m.net();
    assert_eq!(stops(&net, &["A"]), Vec::<String>::new());
    let all = ["VM", "Docker", "Films"];
    let outcome = what_if(&net, &broken(&net, &["A", "B"]));
    let names: Vec<&str> = outcome.stopped().into_iter().map(|n| net.nodes[n].name.as_str()).collect();
    assert_eq!(names, all);
    let why: Vec<&str> =
        outcome.why(net.named("Films").unwrap()).into_iter().map(|n| net.nodes[n].name.as_str()).collect();
    assert_eq!(why, ["Docker", "VM", "A"]);
    // And it all wakes in that order.
    let depth = net.depth();
    let order = ["A", "VM", "Docker", "Films"].map(|n| depth[net.named(n).unwrap()]);
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
    assert_eq!(net.runs_on(net.named("A").unwrap()), 3);
}

#[test]
fn after_it_has_moved_it_is_reached_from_where_it_is() {
    let mut m = Made::new();
    let (a, b) = (m.device(DeviceType::Server, "A", 50.), m.device(DeviceType::Server, "B", 50.));
    let (left, right) = (m.device(DeviceType::Switch, "Left", 9.), m.device(DeviceType::Switch, "Right", 9.));
    let desk = m.device(DeviceType::EndUser, "Desk", 9.);
    m.link(&a, &left);
    m.link(&desk, &left);
    m.link(&left, &right);
    m.link(&right, &b);
    let web = m.service("Web", &[&on(&a), &on(&b)], &[]);
    m.person("Sam", &[&desk], &[&web]);
    let net = m.net();
    assert_eq!(stops(&net, &["A"]), Vec::<String>::new());
    assert_eq!(stops(&net, &["Right"]), Vec::<String>::new());
    assert_eq!(stops(&net, &["A", "Right"]), ["Sam"]);
}

#[test]
fn two_supplies_on_two_feeds_outlive_either() {
    let mut m = Made::new();
    let (left, right) = (m.strip("Left"), m.strip("Right"));
    let (two, one) = (m.device(DeviceType::Server, "Two", 100.), m.device(DeviceType::Server, "One", 100.));
    m.plug(&two, &left);
    m.plug(&two, &right);
    m.plug(&one, &left);
    let net = m.net();
    assert_eq!(stops(&net, &["Left"]), ["One"]);
    assert_eq!(what_if(&net, &broken(&net, &["Right"])).fates[net.named("Two").unwrap()], Fate::Less);
    assert_eq!(stops(&net, &["Left", "Right"]).len(), 2);
    // Each strip carries half of it, and the one that is left all of it.
    let rest = Upset::default();
    let at = |name: &str| net.named(name).unwrap();
    assert!((net.load(at("Left"), &rest).watts - 150.).abs() < 0.1);
    assert!((net.load(at("Right"), &broken(&net, &["Left"])).watts - 100.).abs() < 0.1);
}

#[test]
fn a_rack_with_two_feeds_is_read_as_it_is_drawn() {
    let mut doc = Document::new("Room");
    let kind = rack_kind("std-24u").unwrap();
    let rack = kind.rack("Rack");
    let id = rack.id.clone();
    doc.racks.insert(rack);
    let mut add = |ru: i32, key: &str, name: &str, feed: PowerFeed, watts: f64| {
        let made = gear(key).unwrap();
        let slot = made.slot(ru, made.span_in(kind.height));
        let id = mount_new(&mut doc, made, id.as_str(), &slot).unwrap();
        doc.devices.update(id.as_str(), |d| {
            d.name = name.into();
            if watts > 0. {
                d.watts = Some(watts);
            }
            nexmap_rack::parts::set_feeds(d, &feed);
        });
    };
    add(1, "ups-3u", "UPS A", PowerFeed::A, 0.);
    add(4, "ups-3u", "UPS B", PowerFeed::B, 0.);
    add(8, "pdu-1u", "PDU A", PowerFeed::A, 0.);
    add(9, "pdu-1u", "PDU B", PowerFeed::B, 0.);
    add(12, "server-1u", "Host", PowerFeed::Both, 200.);
    add(14, "sw-48", "Switch", PowerFeed::A, 80.);
    for ups in ["UPS A", "UPS B"] {
        let id = doc.devices.iter().find(|d| d.name == ups).unwrap().id.clone();
        doc.devices.update(id.as_str(), |d| d.battery_wh = Some(900.));
    }
    let net = Net::new(&doc);
    assert_eq!(stops(&net, &["PDU A"]), ["Switch"]);
    assert_eq!(stops(&net, &["PDU B"]), Vec::<String>::new());
    // Without the mains both batteries carry it, and B longer, with less on it.
    let outcome = what_if(&net, &Upset { broken: [0].into(), ..Upset::default() });
    let names: Vec<&str> = outcome.batteries.iter().map(|b| net.nodes[b.0].name.as_str()).collect();
    assert_eq!(names, ["UPS A", "UPS B"]);
    let host = net.named("Host").unwrap();
    let switch = net.named("Switch").unwrap();
    let after = |n: usize| if let Fate::Stops { after, .. } = outcome.fates[n] { after } else { 0. };
    assert!(after(host) > after(switch) && after(switch) > 1.);
}

/// It has an input on each feed, so what has one supply is on both by it.
#[test]
fn a_transfer_switch_goes_on_from_the_other_feed() {
    let mut doc = Document::new("Room");
    let kind = rack_kind("std-24u").unwrap();
    let rack = kind.rack("Rack");
    let id = rack.id.clone();
    doc.racks.insert(rack);
    let add = |doc: &mut Document, ru: i32, key: &str, name: &str, feed: Option<PowerFeed>| {
        let made = gear(key).unwrap();
        let slot = made.slot(ru, made.span_in(kind.height));
        let id = mount_new(doc, made, id.as_str(), &slot).unwrap();
        doc.devices.update(id.as_str(), |d| {
            d.name = name.into();
            if let Some(feed) = &feed {
                nexmap_rack::parts::set_feeds(d, feed);
            }
        });
    };
    add(&mut doc, 1, "ups-3u", "UPS A", Some(PowerFeed::A));
    add(&mut doc, 8, "pdu-1u", "PDU A", Some(PowerFeed::A));
    add(&mut doc, 14, "sw-48", "Switch", Some(PowerFeed::A));
    let net = Net::new(&doc);
    assert_eq!(stops(&net, &["PDU A"]), ["Switch"]);
    add(&mut doc, 10, "transfer", "ATS", None);
    // With nothing on the other feed it has one input like everything else.
    assert_eq!(stops(&Net::new(&doc), &["PDU A"]), ["Switch", "ATS"]);
    add(&mut doc, 12, "pdu-1u", "PDU B", Some(PowerFeed::B));
    let net = Net::new(&doc);
    assert_eq!(stops(&net, &["PDU A"]), Vec::<String>::new());
    // The other input goes on when the battery's side is gone.
    assert_eq!(stops(&net, &["UPS A", "PDU A"]), Vec::<String>::new());
    assert_eq!(stops(&net, &["ATS", "PDU A"]), ["Switch"]);
}

#[test]
fn a_battery_that_takes_over_lasts_less_than_it_would_have() {
    let mut m = Made::new();
    let (small, large) = (m.ups("Small", 50.), m.ups("Large", 100.));
    let host = m.device(DeviceType::Server, "Host", 100.);
    m.plug(&host, &small);
    m.plug(&host, &large);
    let net = m.net();
    let outcome = what_if(&net, &Upset { broken: [0].into(), ..Upset::default() });
    // 50 W from each for an hour, and then 100 W from the 50 Wh that are left.
    let minutes: Vec<f32> = outcome.batteries.iter().map(|b| b.1.round()).collect();
    assert_eq!(minutes, [60., 90.]);
    assert_eq!(outcome.words(&net), "1 device stops after 90 minutes.");
}

#[test]
fn what_the_design_does_not_say_is_not_taken_for_a_fault() {
    let mut m = Made::new();
    // No cable is drawn anywhere, and one service has no place.
    let (a, b) = (m.device(DeviceType::Server, "A", 50.), m.device(DeviceType::Server, "B", 50.));
    let desk = m.device(DeviceType::EndUser, "Desk", 50.);
    let store = m.service("Store", &[&on(&a)], &[]);
    let loose = m.service("Somewhere", &[], &[]);
    let web = m.service("Web", &[&on(&b)], &[&[&store], &[&loose], &[&Target::device("gone".into())]]);
    m.person("Sam", &[&desk], &[&web, &Target::internet()]);
    let net = m.net();
    assert!(net.solve(&Upset::default()).up.iter().all(|up| *up));
    assert_eq!(stops(&net, &["Desk"]), ["Sam"]);
    // How Sam gets to Web is not drawn. Without Web he stops all the same.
    assert_eq!(stops(&net, &["Somewhere"]), ["Web", "Sam"]);
    assert_eq!(stops(&net, &["Store"]), ["Web", "Sam"]);
    // Web and the store, Web and what is gone, Sam and Web, Sam and the outside.
    assert_eq!(net.unclear.len(), 4);
}

#[test]
fn a_service_on_the_internet_is_out_of_reach_without_the_line() {
    let mut m = Made::new();
    let (line, router) = (m.device(DeviceType::Isp, "Line", 0.), m.device(DeviceType::Router, "Router", 9.));
    let laptop = m.device(DeviceType::Laptop, "Laptop", 30.);
    m.link(&line, &router);
    m.link(&router, &laptop);
    let mail = m.service("Mail", &[&Target::internet()], &[]);
    m.person("Sam", &[&laptop], &[&mail]);
    let net = m.net();
    for gone in ["Line", "Router"] {
        // Mail goes on, for everybody else.
        assert_eq!(stops(&net, &[gone]), ["Sam"], "{gone}");
    }
}

#[test]
fn a_virtual_machine_that_is_drawn_stops_with_its_host() {
    let mut m = Made::new();
    let (host, vm) = (m.device(DeviceType::Server, "Host", 50.), m.device(DeviceType::Vm, "vm-1", 0.));
    let (switch, desk) =
        (m.device(DeviceType::Switch, "Switch", 9.), m.device(DeviceType::EndUser, "Desk", 9.));
    m.link(&host, &switch);
    m.link(&desk, &switch);
    let _ = m.service("VM", &[&on(&host)], &[]);
    let id = m.0.services.at(0).unwrap().id.clone();
    m.0.services.update(id.as_str(), |s| s.device_id = Some(vm.clone()));
    // On the device of the diagram, which is the same machine.
    let web = m.service("Web", &[&on(&vm)], &[]);
    m.person("Sam", &[&desk], &[&web]);
    let net = m.net();
    assert!(net.unclear.is_empty());
    let mut stopped = stops(&net, &["Host"]);
    stopped.sort();
    assert_eq!(stopped, ["Sam", "VM", "Web", "vm-1"]);
}

#[test]
fn cords_and_services_that_go_in_circles_end() {
    let mut m = Made::new();
    let (a, b) = (m.strip("One"), m.strip("Two"));
    m.plug(&a, &b);
    m.plug(&b, &a);
    m.plug(&a, &a);
    let host = m.device(DeviceType::Server, "Host", 50.);
    m.plug(&host, &b);
    let first = m.service("First", &[], &[]);
    let second = m.service("Second", &[&first], &[&[&first]]);
    let id = first.service_id().unwrap();
    m.0.services.update(id.as_str(), |s| {
        s.runs_on = vec![second.clone()];
        s.needs = vec![Need::new([second.clone()])];
    });
    let net = m.net();
    assert!(net.solve(&Upset::default()).up.iter().all(|up| *up));
    // No strip lives on power from the other.
    let out = net.solve(&Upset { broken: [0].into(), ..Upset::default() });
    for name in ["One", "Two", "Host"] {
        assert!(!out.up[net.named(name).unwrap()], "{name}");
    }
    assert_eq!(stops(&net, &["First"]), ["Second"]);
    assert_eq!(net.depth().len(), net.nodes.len());
}

#[test]
fn a_cable_through_two_panels_joins_what_is_at_its_ends() {
    let mut doc = Document::new("Panels");
    let layer = doc.layers.at(0).unwrap().id.clone();
    let mut add = |kind: DeviceType, name: &str, ports: usize| {
        let mut device = Device { name: name.into(), ..Device::new(kind, 0., 0., layer.clone()) };
        device.interfaces = (0..ports).map(|n| Interface::new(format!("{n}"))).collect();
        // The front of a panel is joined to its rear.
        if device.device_type == DeviceType::PatchPanel {
            let ids: Vec<Id> = device.interfaces.iter().map(|p| p.id.clone()).collect();
            device.interfaces[0].through_to = Some(ids[1].clone());
            device.interfaces[1].through_to = Some(ids[0].clone());
        }
        let port =
            |n: usize| PortRef { device_id: device.id.clone(), iface_id: device.interfaces[n].id.clone() };
        let ends = [port(0), port(ports - 1)];
        doc.devices.insert(device);
        ends
    };
    let host = add(DeviceType::Server, "Host", 1);
    let near = add(DeviceType::PatchPanel, "Near", 2);
    let far = add(DeviceType::PatchPanel, "Far", 2);
    let switch = add(DeviceType::Switch, "Switch", 1);
    let mut cable = |a: &PortRef, b: &PortRef| {
        let made = connect(&mut doc, a.clone(), b.clone(), "#2563eb", Default::default());
        assert!(made.is_ok());
    };
    cable(&host[0], &near[0]);
    cable(&near[1], &far[1]);
    cable(&far[0], &switch[0]);
    let net = Net::new(&doc);
    let joined: Vec<_> = net.leads.iter().filter(|l| !l.power).map(|l| (l.from, l.to)).collect();
    assert_eq!(joined, [(net.named("Host").unwrap(), net.named("Switch").unwrap())]);
}

/// A thousand devices with two thousand services: what a release build does in under 5 ms.
fn large() -> Document {
    let mut m = Made::new();
    let core = m.device(DeviceType::Switch, "Core", 90.);
    let line = m.device(DeviceType::Isp, "Line", 0.);
    m.link(&core, &line);
    let ups: Vec<Id> = (0..10).map(|n| m.ups(&format!("UPS {n}"), 400.)).collect();
    let mut hosts = Vec::new();
    for s in 0..48 {
        let switch = m.device(DeviceType::Switch, &format!("Switch {s}"), 40.);
        m.link(&core, &switch);
        m.plug(&switch, &ups[s % ups.len()]);
        for d in 0..19 {
            let kind = if d < 5 { DeviceType::Server } else { DeviceType::EndUser };
            let device = m.device(kind, &format!("Device {s}-{d}"), 100.);
            m.link(&switch, &device);
            if d < 5 {
                m.plug(&device, &ups[(s + d) % ups.len()]);
                m.plug(&device, &ups[(s + d + 3) % ups.len()]);
                hosts.push(device);
            }
        }
    }
    let mut made: Vec<Target> = Vec::new();
    for n in 0..2000usize {
        let host = on(&hosts[n % hosts.len()]);
        let runs = if n % 4 == 0 || n < 240 { host } else { made[n - 240].clone() };
        let needs: Vec<Vec<Target>> = (1..=3)
            .filter(|k| n > 40 * k)
            .map(|k| vec![made[(n * 7 * k) % n].clone(), made[(n * 13 * k + 5) % n].clone()])
            .collect();
        let needs: Vec<Vec<&Target>> = needs.iter().map(|n| n.iter().collect()).collect();
        let needs: Vec<&[&Target]> = needs.iter().map(Vec::as_slice).collect();
        made.push(m.service(&format!("Service {n}"), &[&runs], &needs));
    }
    m.0
}

#[test]
fn a_large_design_is_worked_out_at_once() {
    let doc = large();
    assert!(doc.devices.len() > 960 && doc.services.len() == 2000);
    let from = Instant::now();
    let net = Net::new(&doc);
    let built = from.elapsed();
    let mut slowest = std::time::Duration::ZERO;
    for name in ["Core", "UPS 0", "Switch 3", "Service 0", "The mains"] {
        let upset = broken(&net, &[name]);
        let from = Instant::now();
        let state = net.solve(&upset);
        slowest = slowest.max(from.elapsed());
        assert!(state.up.iter().any(|up| !up));
    }
    let from = Instant::now();
    let outcome = what_if(&net, &broken(&net, &["The mains"]));
    println!("read {built:?}, solved in {slowest:?}, to the last battery in {:?}", from.elapsed());
    assert!(outcome.batteries.len() == 10 && net.unclear.is_empty());
    // A debug build on a busy machine is many times slower.
    if !cfg!(debug_assertions) {
        assert!(slowest.as_millis() < 5, "{slowest:?}");
    }
}

#[test]
fn an_empty_document_and_one_of_everything_do_no_harm() {
    let nothing = Net::new(&Document::new("Empty"));
    assert_eq!(nothing.nodes[0].kind, Kind::Mains);
    for kind in DeviceType::ALL {
        let mut m = Made::new();
        let id = m.device(kind.clone(), "It", -5.);
        m.service("On it", &[&on(&id)], &[]);
        let net = m.net();
        assert!(net.solve(&Upset::default()).up.iter().all(|up| *up), "{kind}");
    }
}

#[test]
fn nothing_of_the_network_goes_over_a_console() {
    let mut made = Made::new();
    let (host, screen) =
        (made.device(DeviceType::Server, "Host", 50.), made.device(DeviceType::KvmSwitch, "Keys", 5.));
    let needy = |made: &mut Made| made.service("Films", &[&on(&host)], &[&[&on(&screen)]]);
    needy(&mut made);
    made.link(&screen, &host);
    let link = made.0.links.ids().next().cloned().unwrap();
    for (words, joined) in
        [("Ethernet", true), ("HDMI + USB console", false), ("Power over Ethernet", true), ("Serial", false)]
    {
        made.0.links.update(link.as_str(), |l| l.link_type = Some(words.into()));
        let net = Net::new(&made.0);
        assert_eq!(net.unclear.is_empty(), joined, "{words}");
    }
}

#[test]
fn what_is_fed_over_its_network_cable_goes_with_the_switch() {
    let mut made = Made::new();
    let switch = made.device(DeviceType::Switch, "Switch", 30.);
    let radio = made.device(DeviceType::IotGateway, "Radio", 3.);
    made.link(&switch, &radio);
    let net = Net::new(&made.0);
    assert!(stops(&net, &["Switch"]).iter().all(|n| n != "Radio"), "it is in the wall");
    let link = made.0.links.ids().next().cloned().unwrap();
    made.0.links.update(link.as_str(), |l| l.link_type = Some("PoE+".into()));
    let net = Net::new(&made.0);
    assert!(stops(&net, &["Switch"]).contains(&"Radio".to_owned()));
}

/// Of a UPS nobody knows how long it lasts, and it may be the first to be empty.
#[test]
fn a_time_that_nobody_knows_is_never_a_number() {
    use nexmap_running::plan::{Ask, Design, Key, advice};
    let said = |sizes: [f64; 2]| {
        let mut m = Made::new();
        for (i, wh) in sizes.into_iter().enumerate() {
            let ups = m.ups(&format!("ups-0{}", i + 1), wh);
            let host = m.device(DeviceType::Server, &format!("Host {i}"), 200.);
            m.plug(&host, &ups);
            m.service(&format!("Service {i}"), &[&Target::device(host)], &[]);
        }
        let design = Design::new(&m.0);
        advice(&design, &Ask::new(&design, &[Key::Mains]).unwrap()).unwrap()
    };
    let end = "That is the time to shut things down in good order.";
    let first = said([400., 900.]);
    assert!(first.starts_with("The first battery is empty after ") && first.ends_with(end), "{first}");
    let hours = first.strip_prefix("The first battery is").unwrap().strip_suffix(end).unwrap();
    assert_eq!(said([400., 0.]), format!("ups-01 is{hours}How long ups-02 lasts is not known. {end}"));
    assert_eq!(said([0., 0.]), "How long ups-01 and ups-02 last is not known.");
}
