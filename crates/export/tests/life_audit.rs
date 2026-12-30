//! Small designs by hand for what the audit of Lifelines found, and what every view says of the
//! ready-made ones. The random comparison with a calculation of its own is in `life_known.rs`.

#![allow(clippy::unwrap_used)]

use nexmap_model::*;
use nexmap_running::plan::{Ask, Design, Key};

#[path = "life_views/mod.rs"]
mod views;
use views::{options, views};

// ---- probes: small designs by hand, printed as every view has them ----

use nexmap_export::onesheet::{read::Facts, stops::Stops};
use nexmap_running::{
    cut::Ways,
    net::{Net, Upset},
    tale::{Mishap, Tale, words},
};

/// A design from a typed list, with ids that are the names.
fn typed(text: &str) -> Document {
    let mut doc = Document::new("Probe");
    let told = nexmap_running::typed::enter(&mut doc, text);
    for t in told.iter().filter(|t| t.unclear.is_some()) {
        println!("   (typed line {}: {:?})", t.line, t.unclear);
    }
    doc
}

fn dev(doc: &Document, name: &str) -> Id {
    doc.devices.iter().find(|d| d.name == name).unwrap_or_else(|| panic!("{name}")).id.clone()
}

fn svc(doc: &Document, name: &str) -> Id {
    doc.services.iter().find(|d| d.name == name).unwrap_or_else(|| panic!("{name}")).id.clone()
}

fn key(doc: &Document, name: &str) -> Key {
    match name {
        "mains" => Key::Mains,
        "internet" => Key::Internet,
        _ if doc.devices.iter().any(|d| d.name == name) => Key::Device(dev(doc, name)),
        _ => Key::Service(svc(doc, name)),
    }
}

/// What the plan, the sheet and the rooms say when this is gone.
fn say(doc: &Document, names: &[&str]) {
    let design = Design::new(doc);
    let keys: Vec<Key> = names.iter().map(|n| key(doc, n)).collect();
    println!("-- without {names:?}");
    let Some(ask) = Ask::whole(&design, &keys) else { return println!("   nothing asked") };
    println!("   plan : {}", ask.sentence(&design));
    let who: u32 = design
        .things
        .iter()
        .enumerate()
        .filter(|(i, _)| ask.notices(*i))
        .map(|(_, t)| if let nexmap_running::plan::Is::People(n) = t.is { n } else { 0 })
        .sum();
    let name = |i: usize| design.things[i].name.to_string();
    println!(
        "          {who} notice; cut {:?}; back {:?}",
        ask.cut.iter().map(|i| name(*i)).collect::<Vec<_>>(),
        ask.back(&design).into_iter().map(name).collect::<Vec<_>>()
    );
    println!(
        "          ends {:?}",
        (0..design.things.len())
            .filter(|i| ask.end(*i).is_finite())
            .map(|i| (name(i), ask.end(i)))
            .collect::<Vec<_>>()
    );
    println!(
        "          batteries {:?}",
        ask.batteries.iter().map(|(i, m)| (name(*i), *m)).collect::<Vec<_>>()
    );
    let facts = Facts::read(doc);
    if let Some(stops) = Stops::new(&facts, &keys) {
        println!("   sheet: {:?}", stops.words(&facts));
    }
    let net = Net::new(doc);
    let nodes = keys.iter().filter_map(|k| match k {
        Key::Mains => Some(0),
        Key::Device(id) => net.of(id),
        Key::Service(id) => net.of_service(id),
        _ => None,
    });
    let nodes: Vec<usize> = nodes.collect();
    if let [one] = nodes.as_slice() {
        let calm = Tale::calm(&net);
        let line = net.nodes[*one].sort == Some(DeviceType::Isp);
        let mishap = if *one == 0 {
            Mishap::Outage
        } else if line {
            Mishap::Digger
        } else {
            Mishap::Coffee(*one)
        };
        let tale = Tale::happen(&net, mishap, 0., &calm).and_cut(&net, &Ways::new(doc));
        println!("   rooms: {:?}", words(&net, &tale, 60.).then);
    }
}

fn person(doc: &mut Document, name: &str, at: &[&str], needs: &[Target]) {
    let devices = at.iter().map(|n| dev(doc, n)).collect();
    doc.people.insert(Person {
        devices,
        needs: needs.iter().map(|t| Need::new([t.clone()])).collect(),
        ..Person::new(name, PersonKind::Person)
    });
}

#[test]
#[ignore = "prints"]
fn probes() {
    println!("\n#1 somebody without a device needs the internet, and one uses online mail");
    let mut d = typed("Internet > Router\nMail: online");
    println!("   services {:?}", d.services.iter().map(|s| (&s.name, &s.runs_on)).collect::<Vec<_>>());
    person(&mut d, "Family", &[], &[Target::internet()]);
    let mail = Target::service(svc(&d, "Mail"));
    person(&mut d, "Office", &[], &[mail]);
    say(&d, &["Internet"]);
    say(&d, &["internet"]);

    println!("\n#2 a service needs the internet and no cable of its machine is drawn");
    let mut d = typed("Internet > Router\nbox: server\n  Sync: service");
    let sync = svc(&d, "Sync");
    d.services.update(sync.as_str(), |s| s.needs = vec![Need::new([Target::internet()])]);
    say(&d, &["Internet"]);

    println!("\n#3 two name servers, the way to the second not drawn, then with neither drawn");
    for links in [
        "core: switch\n  a: server\n    dns-1: service\n  c: server\n    Web: service, needs dns-1 or dns-2\nb: server\n  dns-2: service",
        "a: server\n  dns-1: service\nc: server\n  Web: service, needs dns-1 or dns-2\nb: server\n  dns-2: service",
    ] {
        let d = typed(links);
        println!(
            "   needs {:?}",
            d.services
                .iter()
                .map(|s| (&s.name, s.needs.iter().map(|n| n.any_of.len()).collect::<Vec<_>>()))
                .collect::<Vec<_>>()
        );
        say(&d, &["dns-1"]);
    }

    println!("\n#4 a server that is on a UPS and in the wall: how long the battery lasts");
    let mut d = typed("Router\nbox: server\n  Web: service\nups: UPS\n  box");
    let (bx, ups) = (dev(&d, "box"), dev(&d, "ups"));
    d.devices.update(bx.as_str(), |x| x.watts = Some(200.));
    d.devices.update(ups.as_str(), |x| x.battery_wh = Some(200.));
    d.plugs.insert(Plug::new(bx.clone(), None));
    println!("   plugs {:?}", d.plugs.iter().map(|p| (&p.device_id, &p.into_id)).collect::<Vec<_>>());
    let design = Design::new(&d);
    println!("   plan shows the UPS as {:?}", design.things[design.at(&Key::Device(ups)).unwrap()].is);
    let f = Facts::read(&d);
    println!("   sheet: {}", nexmap_export::onesheet::stops::cut_words(&f, 0));
    say(&d, &["mains"]);

    println!("\n#5 somebody at two devices");
    let mut d = typed(
        "Router\n  core: switch\n    desk: workstation\n    box: server\n      Web: service\n  tablet: laptop",
    );
    let web = Target::service(svc(&d, "Web"));
    person(&mut d, "Sam", &["tablet", "desk"], std::slice::from_ref(&web));
    println!(
        "   links {:?}",
        d.links
            .iter()
            .map(|l| (
                d.devices.get(l.source_id.as_str()).map(|x| x.name.clone()),
                d.devices.get(l.target_id.as_str()).map(|x| x.name.clone())
            ))
            .collect::<Vec<_>>()
    );
    say(&d, &["Router"]);

    println!("\n#6 the order: api needs db over a switch, web needs api; and a NAS without services");
    let d = typed(
        "core: switch\n  one: server\n    db: service\n  two: server\n    api: service, needs db\n  three: server\n    web: service, needs api\n  vault: NAS",
    );
    let mut d = d;
    let (db, vault) = (svc(&d, "db"), dev(&d, "vault"));
    d.services.update(db.as_str(), |s| s.needs = vec![Need::new([Target::device(vault)])]);
    say(&d, &["mains"]);

    println!("\n#7 what is deleted and was needed");
    let mut d =
        typed("core: switch\n  vault: NAS\n  box: server\n    Mine: service\n    Web: service, needs Mine");
    let (web, mine, vault) = (svc(&d, "Web"), svc(&d, "Mine"), dev(&d, "vault"));
    nexmap_running::plan::join(&mut d, &Key::Service(web.clone()), &Key::Device(vault.clone())).unwrap();
    person(&mut d, "Sam", &[], &[Target::service(mine.clone())]);
    let show = |d: &Document| {
        println!(
            "   Web needs {:?}, Sam {:?}; missing {:?}; gaps {:?}",
            d.services
                .get(web.as_str())
                .unwrap()
                .needs
                .iter()
                .map(|n| (n.role.clone(), n.notes.clone(), n.any_of.len()))
                .collect::<Vec<_>>(),
            d.people
                .at(0)
                .unwrap()
                .needs
                .iter()
                .map(|n| (n.role.clone(), n.any_of.len()))
                .collect::<Vec<_>>(),
            Design::new(d).missing(),
            Design::new(d).gaps().iter().map(|g| g.words.clone()).collect::<Vec<_>>()
        )
    };
    show(&d);
    let mut e = d.clone();
    e.remove_services(&[mine].into());
    show(&e);
    let mut e = d.clone();
    e.remove_devices(&[vault].into());
    show(&e);

    println!("\n#8 a move to another machine when the power goes, a strip later than the switch");
    let mut d = typed(
        "Internet > gate\ngate: router\n  core: switch\n    a: server\n  b: server\nups: UPS\n  gate\n  b",
    );
    let strip = {
        let mut s = Device::new(DeviceType::Ups, 0., 0., d.layers.at(0).unwrap().id.clone());
        s.name = "strip".into();
        s.look = Some("strip".into());
        let id = s.id.clone();
        d.devices.insert(s);
        id
    };
    let (a, b) = (dev(&d, "a"), dev(&d, "b"));
    d.plugs.insert(Plug::new(a.clone(), Some(strip.clone())));
    let mut vm = Service::new("Shop");
    vm.runs_on = vec![Target::device(a), Target::device(b)];
    vm.needs = vec![Need::new([Target::internet()])];
    d.services.insert(vm);
    say(&d, &["mains"]);
    say(&d, &["strip"]);
    say(&d, &["core"]);
    say(&d, &["a"]);

    println!("\n#9 two cords: plugged into a UPS again");
    let mut d = typed("box: server\nups: UPS\nups 2: UPS");
    let (bx, u, v) = (dev(&d, "box"), dev(&d, "ups"), dev(&d, "ups 2"));
    d.plugs.insert(Plug::new(bx.clone(), Some(u.clone())));
    d.plugs.insert(Plug::new(bx.clone(), None));
    println!("   before {:?}", d.plugs.iter().map(|p| p.into_id.is_some()).collect::<Vec<_>>());
    println!(
        "   {:?} after {:?}",
        nexmap_running::plan::plug(&mut d, &bx, Some(&v)),
        d.plugs.iter().map(|p| p.into_id.is_some()).collect::<Vec<_>>()
    );

    println!("\n#10 needs one of two, and one of them is gone from the file");
    let mut d = typed("a: server\n  x: service\n  Web: service, needs x");
    let web = svc(&d, "Web");
    d.services.update(web.as_str(), |s| {
        s.needs[0].any_of.push(Target::service("nowhere".into()));
    });
    say(&d, &["x"]);
    println!("   people who need what is not here: {:?}", {
        let mut e = d.clone();
        person(&mut e, "Sam", &[], &[Target::service("nowhere".into())]);
        Design::new(&e).missing()
    });

    println!("\n#11 the second battery in the rooms");
    let mut d = typed("a: server\n  x: service\nb: server\n  y: service\nups 1: UPS\n  a\nups 2: UPS\n  b");
    for (n, wh) in [("ups 1", 50.), ("ups 2", 100.)] {
        let id = dev(&d, n);
        d.devices.update(id.as_str(), |x| x.battery_wh = Some(wh));
    }
    for n in ["a", "b"] {
        let id = dev(&d, n);
        d.devices.update(id.as_str(), |x| x.watts = Some(100.));
    }
    say(&d, &["mains"]);
    let net = Net::new(&d);
    let calm = Tale::calm(&net);
    let mut tale = Tale::happen(&net, Mishap::Outage, 0., &calm);
    println!("   rooms at first: {}", words(&net, &tale, 1.).then);
    let mut clock: f32 = 0.;
    while tale.runs_out(&net, clock).is_none() {
        clock += 0.05;
        if clock > 1000. {
            break;
        }
    }
    tale = tale.runs_out(&net, clock).unwrap();
    println!(
        "   rooms when the first is empty ({} minutes in): {}",
        clock / nexmap_running::tale::MINUTE,
        words(&net, &tale, 0.3).then
    );

    println!("\n#12 data on a share that is not said to be needed, and open through a proxy");
    let mut d = typed(
        "core: switch\n  vault: NAS\n    photos: NFS\n  box: server\n    Caddy: open, 443/tcp\n    Gallery: open through Caddy",
    );
    let (g, ph) = (svc(&d, "Gallery"), svc(&d, "photos"));
    d.services.update(g.as_str(), |s| s.data_on = vec![Target::service(ph)]);
    say(&d, &["vault"]);
    say(&d, &["Caddy"]);
    let _ = Upset::default();
}

fn in_rack(
    doc: &mut Document,
    ru: i32,
    key: &str,
    name: &str,
    feed: Option<PowerFeed>,
    edit: impl FnOnce(&mut Device),
) -> Id {
    use nexmap_rack::{
        catalogue::{gear, rack_kind},
        placement::mount_new,
    };
    let kind = rack_kind("std-24u").unwrap();
    if doc.racks.is_empty() {
        doc.racks.insert(kind.rack("Rack"));
    }
    let rack = doc.racks.at(0).unwrap().id.clone();
    let made = gear(key).unwrap();
    let slot = made.slot(ru, made.span_in(kind.height));
    let id = mount_new(doc, made, rack.as_str(), &slot).unwrap();
    doc.devices.update(id.as_str(), |d| {
        d.name = name.into();
        if let Some(feed) = &feed {
            nexmap_rack::parts::set_feeds(d, feed);
        }
        edit(d);
    });
    id
}

fn racks_say(doc: &Document) {
    use nexmap_rack::{
        Fleet,
        gear::Feed,
        power::{RackPower, leads},
    };
    let fleet = Fleet::new(doc);
    let all = leads(doc);
    for rack in fleet.racks() {
        let p = RackPower::with_leads(rack, fleet.gear_in(rack.id.as_str()), &all);
        let names = |ids: std::collections::BTreeSet<Id>| {
            ids.iter().map(|i| doc.devices.get(i.as_str()).unwrap().name.clone()).collect::<Vec<_>>()
        };
        println!(
            "   racks: dark now {:?}, if A fails {:?}, if B fails {:?}",
            names(p.dark_now()),
            names(p.dark_if(Feed::A)),
            names(p.dark_if(Feed::B))
        );
    }
}

fn cable(doc: &mut Document, a: (&Id, usize), b: (&Id, usize)) {
    let end = |doc: &Document, (d, n): (&Id, usize)| {
        let own = doc.devices.get(d.as_str()).unwrap();
        let ports: Vec<_> =
            own.interfaces.iter().filter(|p| !nexmap_rack::gear::is_power_port(own, p)).collect();
        PortRef { device_id: d.clone(), iface_id: ports[n].id.clone() }
    };
    let (a, b) = (end(doc, a), end(doc, b));
    doc.rack_cables.insert(RackCable::new(a, b, "#2563eb"));
}

#[test]
#[ignore = "prints"]
fn racks() {
    println!("\n#20 cabled in the rack only: the switch goes");
    let mut d = Document::new("Rack");
    let sw = in_rack(&mut d, 14, "sw-48", "Switch", None, |_| {});
    let fw = in_rack(&mut d, 16, "sw-48", "Core", None, |_| {});
    let a = in_rack(&mut d, 10, "server-1u", "Host", None, |_| {});
    let b = in_rack(&mut d, 12, "server-1u", "Other", None, |_| {});
    cable(&mut d, (&sw, 0), (&a, 0));
    cable(&mut d, (&sw, 1), (&b, 0));
    cable(&mut d, (&sw, 2), (&fw, 0));
    println!("   links {} cables {}", d.links.len(), d.rack_cables.len());
    say(&d, &["Switch"]);
    let layer = d.layers.at(0).unwrap().id.clone();
    let mut e = d.clone();
    for (x, y) in [(&sw, &a), (&sw, &b), (&sw, &fw)] {
        e.links.insert(Link::new(x.clone(), y.clone(), layer.clone()));
    }
    println!("   the same with links");
    say(&e, &["Switch"]);

    println!("\n#21 two UPS that carry half each, one feed fails");
    let mut d = Document::new("Rack");
    in_rack(&mut d, 1, "ups-3u", "UPS A", Some(PowerFeed::A), |d| d.rated_watts = Some(1000.));
    in_rack(&mut d, 4, "ups-3u", "UPS B", Some(PowerFeed::B), |d| d.rated_watts = Some(1000.));
    in_rack(&mut d, 8, "pdu-1u", "PDU A", Some(PowerFeed::A), |_| {});
    in_rack(&mut d, 9, "pdu-1u", "PDU B", Some(PowerFeed::B), |_| {});
    for n in 0..4 {
        in_rack(&mut d, 12 + n, "server-1u", &format!("Host {n}"), Some(PowerFeed::Both), |d| {
            d.watts = Some(400.)
        });
    }
    racks_say(&d);
    say(&d, &["PDU A"]);
    say(&d, &["UPS A"]);
    say(&d, &["UPS A", "PDU A"]);
    let f = Facts::read(&d);
    println!(
        "   sheet feeds: {:?}",
        f.feeds.iter().map(|t| (&t.name, &t.fine, &t.bad, t.dark, t.things.len())).collect::<Vec<_>>()
    );

    println!("\n#22 a server whose two supplies are both needed");
    for drawn in [false, true] {
        let mut d = Document::new("Rack");
        let pa = in_rack(&mut d, 8, "pdu-1u", "PDU A", Some(PowerFeed::A), |_| {});
        let pb = in_rack(&mut d, 9, "pdu-1u", "PDU B", Some(PowerFeed::B), |_| {});
        let h = in_rack(&mut d, 12, "server-1u", "Host", Some(PowerFeed::Both), |d| {
            d.redundancy = Some(Redundancy::None)
        });
        println!(
            "   supplies {:?} needed {}",
            nexmap_rack::parts::supplies_of(d.devices.get(h.as_str()).unwrap()).len(),
            nexmap_rack::parts::supplies_needed(d.devices.get(h.as_str()).unwrap())
        );
        if drawn {
            let own = d.devices.get(h.as_str()).unwrap().clone();
            let ins: Vec<Id> = own
                .interfaces
                .iter()
                .filter(|p| nexmap_rack::gear::is_power_port(&own, p))
                .map(|p| p.id.clone())
                .collect();
            for (s, i) in [&pa, &pb].into_iter().zip(ins) {
                let strip = d.devices.get(s.as_str()).unwrap();
                let out = strip
                    .interfaces
                    .iter()
                    .find(|p| nexmap_rack::power::is_outlet(strip, p))
                    .unwrap()
                    .id
                    .clone();
                d.rack_cables.insert(RackCable::new(
                    PortRef { device_id: h.clone(), iface_id: i },
                    PortRef { device_id: s.clone(), iface_id: out },
                    "#000000",
                ));
            }
            println!("   with {} cords drawn", d.rack_cables.len());
        }
        racks_say(&d);
        say(&d, &["PDU A"]);
    }

    println!("\n#23 said in Lifelines to be in a UPS, while the rack has no outlet for it");
    let mut d = Document::new("Rack");
    in_rack(&mut d, 8, "pdu-1u", "PDU B", Some(PowerFeed::B), |_| {});
    let h = in_rack(&mut d, 12, "server-1u", "Host", Some(PowerFeed::A), |_| {});
    let mut u = Device::new(DeviceType::Ups, 0., 0., d.layers.at(0).unwrap().id.clone());
    u.name = "Floor UPS".into();
    let u_id = u.id.clone();
    d.devices.insert(u);
    d.services.insert(Service { runs_on: vec![Target::device(h.clone())], ..Service::new("Web") });
    println!("   {:?}", Design::new(&d).without_power());
    println!(
        "   plugged {:?}",
        nexmap_running::plan::join(&mut d, &Key::Device(h.clone()), &Key::Device(u_id))
    );
    println!("   {:?}", Design::new(&d).without_power());
    println!("   into the wall {:?}", nexmap_running::plan::plug(&mut d, &h, None));
    println!("   {:?}", Design::new(&d).without_power());
    racks_say(&d);

    println!("\n#24 two UPS on one feed and no strip");
    let mut d = Document::new("Rack");
    in_rack(&mut d, 1, "ups-3u", "UPS 1", Some(PowerFeed::A), |_| {});
    in_rack(&mut d, 4, "ups-3u", "UPS 2", Some(PowerFeed::A), |_| {});
    in_rack(&mut d, 12, "server-1u", "Host", Some(PowerFeed::A), |_| {});
    in_rack(&mut d, 13, "server-1u", "Host 2", Some(PowerFeed::A), |_| {});
    say(&d, &["UPS 1"]);
    say(&d, &["UPS 2"]);
    say(&d, &["mains"]);

    println!("\n#25 a UPS that is over its rating in a power cut");
    let mut d = Document::new("Rack");
    in_rack(&mut d, 1, "ups-3u", "UPS A", Some(PowerFeed::A), |d| d.rated_watts = Some(300.));
    in_rack(&mut d, 8, "pdu-1u", "PDU A", Some(PowerFeed::A), |_| {});
    in_rack(&mut d, 12, "server-1u", "Host", Some(PowerFeed::A), |d| d.watts = Some(900.));
    racks_say(&d);
    say(&d, &["mains"]);
}

#[test]
#[ignore = "prints"]
fn unknowns() {
    println!("\n#30 a UPS and a server of which nothing is known");
    let mut d = typed("core: switch\n  a: server\n    Shop: service\nUPS\n  a\n  core");
    say(&d, &["mains"]);
    println!("\n#31 the UPS is known, the server's watts are not");
    d.devices.update(dev(&d, "UPS").as_str(), |u| u.battery_wh = Some(100.));
    say(&d, &["mains"]);
    println!("\n#32 half a minute");
    d.devices.update(dev(&d, "a").as_str(), |u| u.watts = Some(20_000.));
    say(&d, &["mains"]);
    println!("\n#33 retired and planned");
    let mut d = typed(
        "core: switch\n  a: server\n  b: server\n    Shop: service, needs old\n  c: server\n    old: service",
    );
    d.devices.update(dev(&d, "c").as_str(), |u| u.status = Some(Lifecycle::Decommissioned));
    d.services.update(svc(&d, "old").as_str(), |u| u.status = Some(Lifecycle::Decommissioned));
    say(&d, &["a"]);
    say(&d, &["b"]);
    println!("\n#34 names that differ only in a mark");
    let d = typed("core: switch\n  web-1: server\n  web 1: server\n  Web1: server");
    println!("   {:?}", d.devices.iter().map(|d| &d.name).collect::<Vec<_>>());
    println!("\n#35 empty design");
    let d = Document::new("Empty");
    say(&d, &["mains"]);
    say(&d, &["internet"]);
    println!("\n#36 one of 1 and one of 2 people");
    let mut d = typed("Internet > Router\nRouter: router\n  pc: computer");
    person(&mut d, "Ann", &["pc"], &[Target::internet()]);
    say(&d, &["Router"]);
}

/// What should be true and is not yet: one small design for each fault. Take the mark off with
/// the fault.
mod faults {
    use super::*;

    fn end(d: &Document, gone: &str, what: &str) -> f32 {
        let design = Design::new(d);
        let ask = Ask::whole(&design, &[key(d, gone)]).unwrap();
        ask.end(design.at(&key(d, what)).unwrap())
    }

    fn notices(d: &Document, gone: &str) -> usize {
        let design = Design::new(d);
        let ask = Ask::whole(&design, &[key(d, gone)]).unwrap();
        (0..design.things.len())
            .filter(|i| matches!(design.things[*i].key, Key::Person(_)) && ask.notices(*i))
            .count()
    }

    fn set(d: &mut Document, name: &str, change: impl FnOnce(&mut Device)) {
        let id = dev(d, name);
        d.devices.update(id.as_str(), change);
    }

    fn order(d: &Document, gone: &str) -> Vec<String> {
        let design = Design::new(d);
        let ask = Ask::whole(&design, &[key(d, gone)]).unwrap();
        ask.back(&design).into_iter().map(|i| design.things[i].name.to_string()).collect()
    }

    fn is_before(all: &[String], a: &str, b: &str) -> bool {
        all.iter().position(|n| n == a) < all.iter().position(|n| n == b)
    }

    #[test]
    #[ignore = "a load without watts is taken for none, and the battery for one without an end"]
    fn a_battery_with_an_unknown_load_is_not_said_to_hold() {
        let d = typed("core: switch\n  a: server\n    Shop: service\nUPS\n  a\n  core");
        let design = Design::new(&d);
        let ask = Ask::whole(&design, &[Key::Mains]).unwrap();
        assert_ne!(ask.sentence(&design), "Nothing else stops.");
    }

    #[test]
    #[ignore = "the page answers nothing for the line itself"]
    fn the_page_does_not_say_that_nothing_stops_without_the_line() {
        let doc = nexmap_running::examples::office();
        let line = doc.devices.iter().position(|d| d.device_type == DeviceType::Isp).unwrap();
        assert!(line < doc.devices.len());
        let mut out = Default::default();
        let page = String::from_utf8(nexmap_export::viewer::html(&doc, &options()).bytes).unwrap();
        let id = doc.devices.at(line).unwrap().id.clone();
        views(&doc, Some(&Key::Device(id)), &mut out, Some(&page));
        assert!(!out.keys().any(|w| w.contains("page")), "{out:?}");
    }

    #[test]
    #[ignore = "a way that starts nowhere counts as there"]
    fn somebody_without_a_device_misses_the_internet() {
        let mut d = typed("Internet > Router");
        person(&mut d, "Family", &[], &[Target::internet()]);
        assert_eq!(notices(&d, "Internet"), 1);
    }

    #[test]
    #[ignore = "the internet is taken for reached where no cable is drawn"]
    fn what_needs_the_internet_misses_it_without_a_cable_drawn() {
        let mut d = typed("Internet > Router\nbox: server\n  Sync: service");
        let sync = svc(&d, "Sync");
        d.services.update(sync.as_str(), |s| s.needs = vec![Need::new([Target::internet()])]);
        assert!(end(&d, "Internet", "Sync").is_finite());
    }

    #[test]
    #[ignore = "the second of two counts for nothing when the way to it is not drawn"]
    fn the_second_name_server_counts_also_without_a_cable_drawn() {
        let d = typed(
            "core: switch\n  a: server\n    dns-1: service\n  c: server\n    Web: service, needs dns-1 or dns-2\nb: server\n  dns-2: service",
        );
        assert!(end(&d, "dns-1", "Web").is_infinite());
    }

    #[test]
    #[ignore = "what is cut off is worked out from the links of the diagram alone"]
    fn a_switch_that_is_cabled_in_the_rack_cuts_off_what_hangs_on_it() {
        let mut d = Document::new("Rack");
        let sw = in_rack(&mut d, 14, "sw-48", "Switch", None, |_| {});
        let core = in_rack(&mut d, 16, "sw-48", "Core", None, |_| {});
        let host = in_rack(&mut d, 10, "server-1u", "Host", None, |_| {});
        cable(&mut d, (&sw, 0), (&host, 0));
        cable(&mut d, (&sw, 2), (&core, 0));
        let design = Design::new(&d);
        assert!(!Ask::whole(&design, &[key(&d, "Switch")]).unwrap().cut.is_empty());
    }

    #[test]
    #[ignore = "half of a load is counted that is whole in a power cut"]
    fn the_time_of_a_battery_is_that_of_a_power_cut() {
        let mut d = typed("Router\nbox: server\n  Web: service\nups: UPS\n  box");
        set(&mut d, "box", |x| x.watts = Some(200.));
        set(&mut d, "ups", |x| x.battery_wh = Some(200.));
        let bx = dev(&d, "box");
        d.plugs.insert(Plug::new(bx, None));
        assert_eq!(end(&d, "mains", "box"), 60.);
        let facts = Facts::read(&d);
        let said = nexmap_export::onesheet::stops::cut_words(&facts, 0);
        assert!(said.contains("60 minutes") || said.contains("1 hour"), "{said}");
    }

    #[test]
    #[ignore = "the second battery begins again when the first is empty"]
    fn a_battery_in_the_rooms_is_not_filled_by_another_one_that_ends() {
        let mut d = typed("a: server\nb: server\nups 1: UPS\n  a\nups 2: UPS\n  b");
        set(&mut d, "ups 1", |x| x.battery_wh = Some(50.));
        set(&mut d, "ups 2", |x| x.battery_wh = Some(100.));
        set(&mut d, "a", |x| x.watts = Some(100.));
        set(&mut d, "b", |x| x.watts = Some(100.));
        let net = Net::new(&d);
        let mut tale = Tale::happen(&net, Mishap::Outage, 0., &Tale::calm(&net));
        // The clock of the rooms begins again with each step.
        let clock = 32. * nexmap_running::tale::MINUTE;
        tale = tale.runs_out(&net, clock).unwrap();
        let left = tale.left(net.of(&dev(&d, "ups 2")).unwrap(), 0.).unwrap();
        assert!(left < 31., "{left}");
    }

    #[test]
    #[ignore = "only needs between services count for the order"]
    fn the_storage_starts_before_what_needs_it() {
        let mut d = typed(
            "core: switch\n  one: server\n    db: service\n  two: server\n    api: service, needs db\n  vault: NAS",
        );
        let (db, vault) = (svc(&d, "db"), dev(&d, "vault"));
        d.services.update(db.as_str(), |s| s.needs = vec![Need::new([Target::device(vault)])]);
        let all = order(&d, "mains");
        assert!(is_before(&all, "vault", "db"), "{all:?}");
    }

    #[test]
    #[ignore = "a need without a word for what it is goes with what filled it"]
    fn a_need_stays_and_is_missing_when_what_filled_it_is_deleted() {
        let mut d = typed("box: server\n  Mine: service\n  Web: service, needs Mine");
        let mine = svc(&d, "Mine");
        d.remove_services(&[mine].into());
        let web = svc(&d, "Web");
        assert_eq!(d.services.get(web.as_str()).unwrap().needs.len(), 1);
    }

    #[test]
    #[ignore = "a service that moves is lost when its first host goes a step later than the switch"]
    fn a_service_moves_whatever_goes_first() {
        let mut d = typed(
            "Internet > gate\ngate: router\n  core: switch\n    a: server\n  b: server\nups: UPS\n  gate\n  b",
        );
        let mut strip = Device::new(DeviceType::Ups, 0., 0., d.layers.at(0).unwrap().id.clone());
        (strip.name, strip.look) = ("strip".into(), Some("strip".into()));
        let (a, b, on) = (dev(&d, "a"), dev(&d, "b"), strip.id.clone());
        d.devices.insert(strip);
        d.plugs.insert(Plug::new(a.clone(), Some(on)));
        for n in ["gate", "b"] {
            set(&mut d, n, |x| x.watts = Some(10.))
        }
        let mut shop = Service::new("Shop");
        shop.runs_on = vec![Target::device(a), Target::device(b)];
        shop.needs = vec![Need::new([Target::internet()])];
        d.services.insert(shop);
        assert!(end(&d, "mains", "Shop") > 1.);
    }

    #[test]
    #[ignore = "a rack without a free outlet wins over what was plugged in by hand"]
    fn a_machine_that_is_plugged_in_by_hand_has_power() {
        let mut d = Document::new("Rack");
        in_rack(&mut d, 8, "pdu-1u", "PDU B", Some(PowerFeed::B), |_| {});
        let host = in_rack(&mut d, 12, "server-1u", "Host", Some(PowerFeed::A), |_| {});
        let mut ups = Device::new(DeviceType::Ups, 0., 0., d.layers.at(0).unwrap().id.clone());
        ups.name = "Floor UPS".into();
        let into = ups.id.clone();
        d.devices.insert(ups);
        nexmap_running::plan::plug(&mut d, &host, Some(&into)).unwrap();
        d.services.insert(Service { runs_on: vec![Target::device(host)], ..Service::new("Web") });
        assert!(Design::new(&d).without_power().is_none());
    }

    #[test]
    #[ignore = "a UPS never gives up for what it cannot carry"]
    fn a_ups_that_cannot_carry_both_halves_stops() {
        let mut d = Document::new("Rack");
        for (n, feed) in [("A", PowerFeed::A), ("B", PowerFeed::B)] {
            let at = if n == "A" { 0 } else { 1 };
            in_rack(&mut d, 1 + 3 * at, "ups-3u", &format!("UPS {n}"), Some(feed.clone()), |d| {
                d.rated_watts = Some(1000.)
            });
            in_rack(&mut d, 8 + at, "pdu-1u", &format!("PDU {n}"), Some(feed), |_| {});
        }
        for n in 0..4 {
            in_rack(&mut d, 12 + n, "server-1u", &format!("Host {n}"), Some(PowerFeed::Both), |d| {
                d.watts = Some(400.)
            });
        }
        assert!(end(&d, "PDU A", "Host 0").is_finite());
    }
}
