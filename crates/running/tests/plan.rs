//! Plans made from designs, and changed as people change them.

#![allow(clippy::unwrap_used)]

use std::{
    collections::HashSet,
    sync::{Arc, atomic::AtomicBool},
    time::Instant,
};

use nexmap_model::*;
use nexmap_running::{
    examples::{self, Example},
    plan::*,
    samples,
};
use nexmap_services::find;

fn at(design: &Design, name: &str) -> usize {
    design.things.iter().position(|t| *t.name == *name).unwrap_or_else(|| panic!("{name}"))
}

fn key(design: &Design, name: &str) -> Key {
    design.things[at(design, name)].key.clone()
}

fn service(document: &Document, name: &str) -> Id {
    document.services.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("{name}")).id.clone()
}

fn device(document: &Document, name: &str) -> Id {
    document.devices.iter().find(|d| d.name == name).unwrap_or_else(|| panic!("{name}")).id.clone()
}

#[test]
fn a_column_with_nothing_in_it_has_no_heading() {
    let names = |document: &Document| -> Vec<String> {
        let sheet = lay(&Design::new(document), Arranged::ByNeed, PAGE);
        sheet.titles.iter().map(|t| t.0.to_string()).collect()
    };
    assert_eq!(names(&examples::home()).len(), 5);
    let mut document = Document::new("Two");
    let layer = document.layers.at(0).unwrap().id.clone();
    let host = Device::new(DeviceType::Server, 0., 0., layer);
    let mut service = Service::new("Films");
    service.runs_on = vec![Target::device(host.id.clone())];
    document.devices.insert(host);
    document.services.insert(service);
    assert_eq!(names(&document), ["What that needs", "Where it runs", "Power"]);
    assert!(names(&Document::new("Nothing")).is_empty());
}

#[test]
fn everything_has_one_place_and_nothing_lies_over_another() {
    let designs = [examples::home(), examples::office(), examples::large(200, 600), examples::bare(), {
        let mut empty = Document::new("Empty");
        empty.people.insert(Person::new("Sam", PersonKind::Person));
        empty
    }];
    for document in designs.iter().chain([&Document::new("Nothing"), &samples::home()]) {
        let design = Design::new(document);
        for arranged in [Arranged::ByMachine, Arranged::ByNeed] {
            let sheet = lay(&design, arranged, PAGE);
            assert!(sheet.size.0.is_finite() && sheet.size.1.is_finite());
            if arranged == Arranged::ByMachine {
                for (i, thing) in design.things.iter().enumerate() {
                    // Power that no machine here stands on has no place, and neither have strips.
                    let unused = matches!(thing.is, Is::Power(_) | Is::Line | Is::Strip(_));
                    let there = sheet.find(i).is_some();
                    assert!(
                        there || unused || thing.folded.is_some(),
                        "{} of {}",
                        thing.name,
                        document.project.name
                    );
                }
            }
            let rows: Vec<_> = sheet
                .spots
                .iter()
                .filter(|s| {
                    matches!(s.part, Part::Row(_) | Part::Host(_) | Part::Foot | Part::Alone | Part::People)
                })
                .collect();
            for (n, a) in rows.iter().enumerate() {
                for b in &rows[n + 1..] {
                    let apart = a.at[0] + a.at[2] <= b.at[0] + 0.1
                        || b.at[0] + b.at[2] <= a.at[0] + 0.1
                        || a.at[1] + a.at[3] <= b.at[1] + 0.1
                        || b.at[1] + b.at[3] <= a.at[1] + 0.1;
                    assert!(apart, "{a:?} {b:?} {}", document.project.name);
                }
            }
        }
    }
}

#[test]
fn the_examples_hold_together() {
    for example in Example::ALL {
        let document = example.document();
        assert!(Running::new(&document).loose().is_empty(), "{example:?}");
        for service in document.services.iter() {
            let kind = service.kind.as_deref().unwrap_or_default();
            assert!(find(kind).is_some(), "{kind}");
        }
        let design = Design::new(&document);
        let unclear: Vec<&str> =
            design.net.unclear.iter().map(|(n, _)| design.net.nodes[*n].name.as_str()).collect();
        assert!(unclear.is_empty(), "{example:?} {unclear:?}");
        let again = load(to_json(&document).unwrap().as_bytes()).unwrap();
        assert_eq!((again.repairs, again.document), (vec![], document));
    }
}

#[test]
fn a_machine_is_shown_with_its_system_and_stands_on_its_ups() {
    let design = Design::new(&examples::office());
    let host = &design.things[at(&design, "Host 1")];
    assert_eq!((host.slug, &*host.address), ("proxmox-ve", "10.20.0.11"));
    assert_eq!(host.feeds, [at(&design, "Rack UPS")]);
    let system = host.system.unwrap();
    assert!(design.things[system].folded.is_some());
    // What runs on it is on the machine, and says so.
    let directory = at(&design, "dc-1");
    assert_eq!(design.above(directory), [at(&design, "Host 1")]);
    assert!(design.children(at(&design, "Host 1")).contains(&directory));
    assert!(matches!(design.things[at(&design, "Rack UPS")].is, Is::Power(Some(m)) if m > 5. && m < 60.));
    assert_eq!(design.address(at(&design, "Nextcloud")).as_ref(), "10.20.0.31");
    // The desks of the diagram are there too, and the strip on the floor is not in the way.
    assert!(matches!(design.things[at(&design, "Floor strip")].is, Is::Strip(_)));
    assert_eq!(design.things[at(&design, "Desk 1")].feeds, [at(&design, "Wall sockets")]);
}

#[test]
fn asked_what_stops_it_says_when_and_who_misses_what() {
    let design = Design::new(&examples::office());
    let ask = Ask::new(&design, &[key(&design, "PostgreSQL")]).unwrap();
    let nextcloud = at(&design, "Nextcloud");
    assert_eq!(ask.end(nextcloud), 0.);
    assert!(ask.end(at(&design, "Passwords")).is_infinite());
    let sales = at(&design, "Sales");
    assert_eq!(ask.missed(&design, sales), [nextcloud]);
    assert!(ask.end(at(&design, "Reception")).is_infinite());
    assert!(advice(&design, &ask).unwrap().contains("one of these"));
    // One of two directory servers is enough.
    let names: Vec<usize> =
        (0..design.things.len()).filter(|i| design.things[*i].slug == "windows-dns").collect();
    let ask = Ask::new(&design, &[design.things[names[0]].key.clone()]).unwrap();
    assert!(ask.end(at(&design, "Traefik")).is_infinite());
    let both: Vec<Key> = names.iter().map(|i| design.things[*i].key.clone()).collect();
    assert_eq!(Ask::new(&design, &both).unwrap().end(at(&design, "Traefik")), 0.);

    let ask = Ask::new(&design, &[Key::Mains]).unwrap();
    let moments = ask.moments(&design);
    assert!(moments.len() == 2 && moments[1].minute > 5. && moments[1].services > 20, "{moments:?}");
    assert_eq!(ask.end(at(&design, "Printer")), 0.);
    // Machines come before what runs on them, and a database before what needs it.
    let back = ask.back(&design);
    let turn = |name: &str| back.iter().position(|i| *i == at(&design, name)).unwrap();
    assert!(turn("Host 2") < turn("PostgreSQL") && turn("PostgreSQL") < turn("Nextcloud"));

    assert!(Ask::new(&design, &[Key::Device("gone".into())]).is_none());
    let ask = Ask::new(&design, &[Key::Internet]);
    assert!(ask.is_none(), "nothing here hangs on the internet as such");
}

#[test]
fn what_carries_the_most_is_known_in_both_directions() {
    let design = Design::new(&examples::office());
    let weights = Weights::new(&design, &Arc::new(AtomicBool::new(false))).unwrap();
    assert_eq!(&*design.things[weights.all[0].thing].name, "Wall sockets");
    let (cloud, base, host) = (at(&design, "Nextcloud"), at(&design, "PostgreSQL"), at(&design, "Host 2"));
    assert!(weights.up(base).unwrap().contains(&cloud));
    assert!([base, host].iter().all(|i| weights.down(cloud).unwrap().contains(i)));
    assert!(Weights::new(&design, &Arc::new(AtomicBool::new(true))).is_none());
}

#[test]
fn a_new_service_offers_what_is_usual_and_what_is_here() {
    let mut document = examples::office();
    let docker = Target::service(service(&document, "Traefik"));
    let on = document.services.get(docker.id.as_ref().unwrap().as_str()).unwrap().runs_on[0].clone();
    let made = add_service(&mut document, Ok(find("gitea").unwrap()), Some(&on));
    let own = document.services.get(made.as_str()).unwrap();
    assert_eq!((own.name.as_str(), &own.runs_on), ("Gitea", &vec![on.clone()]));
    let offered = offers(own);
    assert!(offered.len() >= 3, "{offered:?}");
    let base = service(&document, "PostgreSQL");
    assert!(own.needs.iter().any(|n| n.any_of == [Target::service(base.clone())]));
    assert!(Design::new(&document).things[at(&Design::new(&document), "Gitea")].suggested);
    // One is kept, one is left out, and then all the rest is right.
    let need = own.needs.iter().find(|n| n.any_of == [Target::service(base.clone())]).unwrap().id.clone();
    let port = own.ports[0].id.clone();
    accept(&mut document, &made, &Offer::Need(need.clone()));
    decline(&mut document, &made, &Offer::Port(port.clone()));
    accept_all(&mut document, &made);
    let own = document.services.get(made.as_str()).unwrap();
    assert!(offers(own).is_empty() && own.ports.iter().all(|p| p.id != port));
    assert!(own.needs.iter().any(|n| n.id == need && n.suggested.is_none()));
    let ours = add_service(&mut document, Err("  Timesheet "), None);
    let own = document.services.get(ours.as_str()).unwrap();
    assert_eq!((own.name.as_str(), own.runs_on.len(), offers(own).len()), ("Timesheet", 0, 0));
    let design = Design::new(&document);
    assert_eq!(design.things[at(&design, "Timesheet")].on, design.at(&Key::Nowhere));
    assert_eq!(design.gaps()[0].words, "One has no machine");
}

#[test]
fn every_kind_can_be_added_and_all_of_it_accepted() {
    let mut document = examples::home();
    let on = Target::device(device(&document, "Home server"));
    for kind in nexmap_services::all() {
        let made = add_service(&mut document, Ok(kind), Some(&on));
        accept_all(&mut document, &made);
    }
    let again = load(to_json(&document).unwrap().as_bytes()).unwrap();
    assert_eq!((again.repairs, &again.document), (vec![], &document));
    assert!(!lay(&Design::new(&document), Arranged::ByMachine, PAGE).spots.is_empty());
}

#[test]
fn things_move_with_what_runs_on_them_and_never_onto_themselves() {
    let mut document = examples::office();
    let (apps, docker) = (service(&document, "apps-1"), {
        let traefik = service(&document, "Traefik");
        document.services.get(traefik.as_str()).unwrap().runs_on[0].id.clone().unwrap()
    });
    let refused =
        move_to(&mut document, &[apps.clone()].into(), Some(&Target::service(docker.clone())), None);
    assert!(refused.is_err());
    let host = Target::device(device(&document, "Backup host"));
    let moving = HashSet::from([apps.clone(), docker.clone()]);
    move_to(&mut document, &moving, Some(&host), None).unwrap();
    assert_eq!(document.services.get(apps.as_str()).unwrap().runs_on, std::slice::from_ref(&host));
    // What is in it came along where it was.
    assert_eq!(document.services.get(docker.as_str()).unwrap().runs_on, [Target::service(apps.clone())]);

    // In front of another, and back again.
    let names = |d: &Document| -> Vec<String> {
        Running::new(d).on_service(&docker).iter().map(|s| s.name.clone()).collect()
    };
    let paper = service(&document, "Paperless");
    let first = service(&document, "Traefik");
    let on = Target::service(docker.clone());
    move_to(&mut document, &[paper.clone()].into(), Some(&on), Some(&first)).unwrap();
    assert_eq!(names(&document)[0], "Paperless");
    move_to(&mut document, &[paper].into(), Some(&on), None).unwrap();
    assert_eq!(names(&document).last().unwrap(), "Paperless");
    // Where it moves to when its host is gone is not forgotten.
    let other = Target::device(device(&document, "Host 1"));
    document.services.update(apps.as_str(), |s| s.runs_on.push(other.clone()));
    let second = Target::device(device(&document, "Host 2"));
    move_to(&mut document, &[apps.clone()].into(), Some(&second), None).unwrap();
    assert_eq!(document.services.get(apps.as_str()).unwrap().runs_on.len(), 2);
    assert!(move_to(&mut document, &[apps].into(), Some(&Target::device("gone".into())), None).is_err());
}

#[test]
fn a_join_is_a_need_or_a_cord_and_fills_what_is_missing() {
    let mut document = examples::office();
    let design = Design::new(&document);
    let base = key(&design, "PostgreSQL");
    let docker = design.things[at(&design, "Traefik")].on.unwrap();
    let made = add_service(&mut document, Ok(find("wiki-js").or(find("bookstack")).unwrap()), None);
    // Nothing fills what it needs until it is joined.
    document.services.update(made.as_str(), |s| s.needs.iter_mut().for_each(|n| n.any_of.clear()));
    let count = document.services.get(made.as_str()).unwrap().needs.len();
    let own = Key::Service(made.clone());
    let to = if find("mariadb").is_some() { key(&design, "MariaDB") } else { base.clone() };
    join(&mut document, &own, &to).unwrap();
    let needs = &document.services.get(made.as_str()).unwrap().needs;
    assert_eq!(needs.len(), count, "{needs:?}");
    assert!(join(&mut document, &own, &to).is_err() && join(&mut document, &own, &own).is_err());
    let Joined::Needs(owner, need) = join(&mut document, &base, &key(&design, "Sales")).unwrap() else {
        panic!()
    };
    assert_eq!(owner, key(&design, "Sales"), "people use services, whichever way it was drawn");
    or(&mut document, &owner, &need, &to).unwrap();
    part(&mut document, &owner, &need, &base);
    part(&mut document, &owner, &need, &to);
    let Key::Person(sales) = &owner else { panic!() };
    assert!(document.people.get(sales.as_str()).unwrap().needs.iter().all(|n| n.id != need));
    let _ = docker;

    // A machine is plugged in, and never in a circle.
    let (sign, ups) = (key(&design, "Welcome sign"), key(&design, "Rack UPS"));
    assert_eq!(join(&mut document, &sign, &ups), Ok(Joined::Plugged));
    let again = Design::new(&document);
    assert_eq!(again.things[at(&again, "Welcome sign")].feeds, [at(&again, "Rack UPS")]);
    assert_eq!(join(&mut document, &sign, &Key::Mains), Ok(Joined::Plugged));
    let strip = key(&design, "Floor strip");
    let desk = device(&document, "Floor strip");
    assert!(plug(&mut document, &desk, Some(&desk)).is_err());
    assert_eq!(join(&mut document, &strip, &ups), Ok(Joined::Plugged));
    let ups = device(&document, "Rack UPS");
    assert!(plug(&mut document, &ups, Some(&desk)).is_err());
    assert_eq!(join(&mut document, &sign, &key(&design, "Host 1")), Ok(Joined::Linked));
}

#[test]
fn damaged_designs_are_shown_and_never_stop_anything() {
    let mut document = examples::home();
    let ids: Vec<Id> = document.services.ids().cloned().collect();
    // Two that run on each other, one on something that is gone, and a need of nothing.
    document.services.update(ids[0].as_str(), |s| s.runs_on = vec![Target::service(ids[1].clone())]);
    document.services.update(ids[1].as_str(), |s| s.runs_on = vec![Target::service(ids[0].clone())]);
    document.services.update(ids[2].as_str(), |s| s.runs_on = vec![Target::device("gone".into())]);
    document.services.update(ids[3].as_str(), |s| {
        s.needs = vec![nexmap_model::Need::new([Target::service("gone".into())])]
    });
    document.plugs.insert(Plug::new("gone".into(), Some("gone too".into())));
    // One in another, as deep as a file can say.
    let mut on = Target::device(document.devices.at(0).unwrap().id.clone());
    for n in 0..3000 {
        let made = Service { runs_on: vec![on], ..Service::new(format!("S{n}")) };
        on = Target::service(made.id.clone());
        document.services.insert(made);
    }
    let design = Design::new(&document);
    let services = design.things.iter().filter(|t| t.key.service().is_some()).count();
    assert_eq!(services, document.services.len());
    for arranged in [Arranged::ByMachine, Arranged::ByNeed] {
        assert!(!lay(&design, arranged, PAGE).spots.is_empty());
    }
    let _ = Ask::new(&design, &[design.things[5].key.clone()]).map(|ask| ask.moments(&design));
    let _ = design.gaps();
}

#[test]
fn a_change_of_words_moves_nothing() {
    let mut document = examples::office();
    let before = Design::new(&document).outline();
    let id = service(&document, "Nextcloud");
    document.services.update(id.as_str(), |s| (s.name, s.notes) = ("Files".into(), Some("Hello".into())));
    assert_eq!(Design::new(&document).outline(), before);
    document.services.update(id.as_str(), |s| s.runs_on.clear());
    assert_ne!(Design::new(&document).outline(), before);
}

/// Run with `--release --ignored --nocapture`.
#[test]
#[ignore = "takes time, and only says how much"]
fn how_long_it_takes() {
    for (machines, services) in [(25, 60), (200, 600), (1000, 2000)] {
        let document = examples::large(machines, services);
        let from = Instant::now();
        let design = Design::new(&document);
        let read = from.elapsed();
        let from = Instant::now();
        let sheet = lay(&design, Arranged::ByMachine, PAGE);
        let laid = from.elapsed();
        let from = Instant::now();
        let _ = lay(&design, Arranged::ByNeed, PAGE);
        let need = from.elapsed();
        let from = Instant::now();
        let _ = Ask::new(&design, &[Key::Mains]);
        let asked = from.elapsed();
        let from = Instant::now();
        let _ = Weights::new(&design, &Arc::new(AtomicBool::new(false)));
        println!(
            "{machines} machines, {} services: read {read:?}, by machine {laid:?} ({:?}), by need {need:?}, asked {asked:?}, all weights {:?}",
            document.services.len(),
            sheet.size,
            from.elapsed()
        );
    }
}

#[test]
fn a_line_that_nothing_hangs_on_is_there_and_can_be_joined() {
    let mut document = Document::new("New");
    let layer = document.layers.ids().next().cloned().unwrap_or_default();
    let mut add = |kind, name: &str| {
        let device = nexmap_model::Device {
            name: name.into(),
            ..nexmap_model::Device::new(kind, 0., 0., layer.clone())
        };
        let id = device.id.clone();
        document.devices.insert(device);
        Key::Device(id)
    };
    use nexmap_model::DeviceType::*;
    let (line, router, ups) = (add(Isp, "Line"), add(Router, "Router"), add(Ups, "UPS"));
    let shown = |document: &Document, key: &Key| {
        let design = Design::new(document);
        let at = design.at(key).unwrap();
        lay(&design, Arranged::ByMachine, PAGE).spots.iter().any(|s| s.thing == at)
    };
    assert!([&line, &router, &ups].iter().all(|k| shown(&document, k)));
    assert_eq!(join(&mut document, &line, &router), Ok(Joined::Linked));
    assert!(join(&mut document, &router, &line).is_err(), "once is enough");
    assert_eq!(join(&mut document, &ups, &router), Ok(Joined::Plugged));
    let design = Design::new(&document);
    let feeds = &design.things[design.at(&router).unwrap()].feeds;
    assert_eq!(feeds.len(), 2);
    assert!([&line, &ups].iter().all(|k| feeds.contains(&design.at(k).unwrap())));
}

#[test]
fn a_machine_can_be_said_to_be_in_one_outlet_of_a_ups() {
    use nexmap_model::{Device, DeviceType, Interface};
    use nexmap_running::plan::{outlets, plug, plug_outlet};
    let mut document = Document::new("New");
    let layer = document.layers.ids().next().cloned().unwrap_or_default();
    let mut add = |kind, ports: &[&str]| {
        let mut device = Device::new(kind, 0., 0., layer.clone());
        let port = |n: &&str| Interface { kind: Some("C13".into()), ..Interface::new(*n) };
        device.interfaces = ports.iter().map(port).collect();
        let id = device.id.clone();
        document.devices.insert(device);
        id
    };
    let ups = add(DeviceType::Ups, &["Outlet 1", "Outlet 2"]);
    let (one, two) = (add(DeviceType::Server, &[]), add(DeviceType::Nas, &[]));
    let all = outlets(&document, &ups);
    assert_eq!(all.len(), 2);
    assert!(plug_outlet(&mut document, &one, &all[0].0).is_err(), "not plugged in yet");
    for id in [&one, &two] {
        plug(&mut document, id, Some(&ups)).unwrap();
    }
    plug_outlet(&mut document, &one, &all[0].0).unwrap();
    assert!(plug_outlet(&mut document, &two, &all[0].0).is_err(), "it is taken");
    plug_outlet(&mut document, &two, &all[1].0).unwrap();
    assert_eq!(outlets(&document, &ups)[1].2.as_ref(), Some(&two));
}

/// Two machines that nothing joins, as after pasting a Compose file on them by hand. The
/// database is still there before what needs it, and a circle is said.
#[test]
fn nothing_comes_back_before_what_it_needs() {
    let mut document = Document::new("Shop");
    let layer = document.layers.at(0).unwrap().id.clone();
    for name in ["one", "two"] {
        let own = nexmap_model::Device::new(nexmap_model::DeviceType::Server, 0., 0., layer.clone());
        document.devices.insert(nexmap_model::Device { id: name.into(), name: name.into(), ..own });
    }
    let add = |document: &mut Document, name: &str, on: &str, needs: &[&str]| {
        let mut own = nexmap_model::Service::new(name);
        own.id = name.into();
        own.runs_on = vec![Target::device(on.into())];
        own.needs = needs.iter().map(|n| nexmap_model::Need::new([Target::service((*n).into())])).collect();
        document.services.insert(own);
    };
    add(&mut document, "sign-in", "one", &["database"]);
    add(&mut document, "web", "one", &["sign-in", "cache"]);
    add(&mut document, "cache", "one", &[]);
    add(&mut document, "alone", "one", &[]);
    add(&mut document, "database", "two", &[]);
    let order = |document: &Document| {
        let design = Design::new(document);
        let ask = Ask::new(&design, &[Key::Mains]).unwrap();
        let names = |all: Vec<usize>| -> Vec<String> {
            all.into_iter().map(|i| design.things[i].name.to_string()).collect()
        };
        (names(ask.back(&design)), names(ask.first_back(&design)), ask.circle_words(&design))
    };
    let (all, first, circle) = order(&document);
    let turn = |name: &str| all.iter().position(|n| n == name).unwrap_or_else(|| panic!("{name}"));
    assert!(turn("two") < turn("database") && turn("database") < turn("sign-in"));
    assert!(turn("sign-in") < turn("web") && turn("cache") < turn("web"));
    assert_eq!(all[..first.len()], first, "one order, wherever it is shown");
    assert!(!first.contains(&"alone".to_owned()) && circle.is_none());
    // The database keeps its people in the sign-in, and neither can be the first.
    document
        .services
        .update("database", |s| s.needs = vec![nexmap_model::Need::new([Target::service("sign-in".into())])]);
    let (all, _, circle) = order(&document);
    assert_eq!(all.len(), 7);
    let words = circle.unwrap();
    assert!(words.starts_with("sign-in and database need each other"), "{words}");
}

/// Shop, orders and bus lead back to each other, but the bus goes on with its clock. So the two that
/// stopped are no circle, and the orders come first, whatever is wished.
#[test]
fn a_circle_through_what_goes_on_is_none() {
    use nexmap_model::{Need, Service, StartOrder};
    let mut document = Document::new("Shop");
    let layer = document.layers.at(0).unwrap().id.clone();
    for name in ["one", "two"] {
        let own = Device::new(DeviceType::Server, 0., 0., layer.clone());
        document.devices.insert(Device { id: name.into(), name: name.into(), ..own });
    }
    let mut add = |name: &str, on: &str, any_of: &[&str], wish: Option<StartOrder>| {
        let any_of: Vec<Target> = any_of.iter().map(|n| Target::service((*n).into())).collect();
        document.services.insert(Service {
            id: name.into(),
            needs: if any_of.is_empty() { Vec::new() } else { vec![Need::new(any_of)] },
            runs_on: vec![Target::device(on.into())],
            start_order: wish,
            ..Service::new(name)
        });
    };
    add("shop", "one", &["orders"], Some(StartOrder::First));
    add("orders", "one", &["bus"], Some(StartOrder::Later));
    add("bus", "two", &["shop", "clock"], None);
    add("clock", "two", &[], None);
    let design = Design::new(&document);
    let ask = Ask::new(&design, &[key(&design, "one")]).unwrap();
    let names: Vec<&str> = ask.back(&design).into_iter().map(|i| design.things[i].name.as_ref()).collect();
    assert_eq!(names, ["one", "orders", "shop"]);
    assert!(ask.circle_words(&design).is_none());
}

/// A wish changes the order, and never puts anything before what it needs.
#[test]
fn a_wished_order_gives_way_to_what_is_needed() {
    use nexmap_model::{Need, Service, StartOrder, StartOrder::*};
    let mut document = Document::new("Shop");
    let layer = document.layers.at(0).unwrap().id.clone();
    for name in ["one", "two"] {
        let own = Device::new(DeviceType::Server, 0., 0., layer.clone());
        document.devices.insert(Device { id: name.into(), name: name.into(), ..own });
    }
    let mut add = |name: &str, on: &str, need: Option<&str>, wish: Option<StartOrder>| {
        let needs = need.iter().map(|n| Need::new([Target::service((*n).into())])).collect();
        let runs_on = vec![Target::device(on.into())];
        document.services.insert(Service {
            id: name.into(),
            needs,
            runs_on,
            start_order: wish,
            ..Service::new(name)
        });
    };
    add("wiki", "one", None, Some(Later));
    add("clock", "one", None, None);
    add("mail", "one", None, Some(Soon));
    add("shop", "two", Some("orders"), Some(First));
    add("orders", "one", Some("files"), None);
    add("files", "one", None, Some(Later));
    let design = Design::new(&document);
    let ask = Ask::new(&design, &[Key::Mains]).unwrap();
    let names = |all: Vec<usize>| -> Vec<String> {
        all.into_iter().map(|i| design.things[i].name.to_string()).collect()
    };
    let all = names(ask.back(&design));
    assert_eq!(all, ["one", "two", "files", "orders", "shop", "mail", "clock", "wiki"]);
    assert_eq!(names(ask.first_back(&design)), all[..5]);
    assert_eq!(
        ask.wish_words(&design).unwrap(),
        "You said that files can wait, but shop is to come first and needs it. So files is started before shop."
    );
    document.services.update("files", |s| s.start_order = None);
    let design = Design::new(&document);
    assert_eq!(Ask::new(&design, &[Key::Mains]).unwrap().wish_words(&design), None);
}

/// What a table names and nobody has explained makes an answer less sure, and is said by its name.
#[test]
fn a_name_that_is_open_is_not_known() {
    use nexmap_model::{Need, Service};
    let mut document = Document::new("Shop");
    let need = Need { named: Some("mail server".into()), ..Need::new([]) };
    document.services.insert(Service { id: "shop".into(), needs: vec![need], ..Service::new("Shop") });
    let known = Service { id: "mail".into(), ..Service::new("Mail server") };
    document.services.insert(known);
    let design = Design::new(&document);
    assert_eq!(
        design.missing().unwrap(),
        "Nobody has said yet what “mail server” is, which 1 service needs."
    );
    let own = &design.things[at(&design, "Shop")].needs[0];
    assert_eq!((&*own.what, own.named.as_deref()), ("“mail server”", Some("mail server")));
    // Joined by hand to the thing of that name, it is answered.
    let key = |id: &str| Key::Service(id.into());
    nexmap_running::plan::join(&mut document, &key("shop"), &key("mail")).unwrap();
    let needs = &document.services.get("shop").unwrap().needs;
    assert_eq!((needs.len(), needs[0].any_of.len(), &needs[0].named), (1, 1, &None));
    assert_eq!(Design::new(&document).missing(), None);
}

/// That a battery stands in the same rack says nothing of what is plugged into it.
#[test]
fn a_battery_in_a_rack_carries_what_somebody_says_it_does() {
    let mut document = Document::new("Rack");
    let layer = document.layers.at(0).unwrap().id.clone();
    let rack = Rack::new("R1", 24);
    let rack_id = rack.id.clone();
    document.racks.insert(rack);
    for (n, (kind, name)) in
        [(DeviceType::Ups, "battery"), (DeviceType::Switch, "switch")].into_iter().enumerate()
    {
        let own = Device { id: name.into(), name: name.into(), ..Device::new(kind, 0., 0., layer.clone()) };
        let (rack_id, ru) = (Some(rack_id.clone()), Some(1 + 3 * n as i32));
        document.devices.insert(Device { rack_id, ru, watts: Some(40.), ..own });
    }
    let lasts = |document: &Document| {
        let design = Design::new(document);
        Ask::new(&design, &[Key::Mains]).unwrap().end(at(&design, "switch"))
    };
    assert_eq!(lasts(&document), 0., "nobody has said that it is on it");
    // The racks count what says nothing of itself on feed A, and so does all the rest.
    document.devices.update("battery", |d| d.power_feed = Some(PowerFeed::A));
    assert!(lasts(&document) > 5., "{}", lasts(&document));
    document.devices.update("battery", |d| d.power_feed = Some(PowerFeed::B));
    assert_eq!(lasts(&document), 0.);
}

/// A switch takes no service with it, and still a good deal: the Plan, Rooms and the numbers of
/// both name the same devices, in designs of every size.
#[test]
fn what_a_switch_cuts_off_is_the_same_wherever_it_is_said() {
    use nexmap_running::{
        net::Net,
        tale::{Mishap, Tale, words},
    };
    let mut document = Document::new("Joined");
    drop(nexmap_running::typed::enter(
        &mut document,
        "Internet\nRouter\n dist-1: switch\n  Till\n  Printer\n  Camera\n  Office computer\n  Back room computer",
    ));
    let at = |document: &Document, name: &str| {
        document.devices.iter().find(|d| d.name == name).unwrap().id.clone()
    };
    let office = at(&document, "Office computer");
    let own = Person { devices: vec![office], ..Person::new("Marie", PersonKind::Person) };
    let marie = Key::Person(own.id.clone());
    document.people.insert(own);
    let design = Design::new(&document);
    let ask = Ask::new(&design, &[Key::Device(at(&document, "dist-1"))]).unwrap();
    // The camera has its power from the switch.
    assert_eq!(ask.sentence(&design), "One device stops with it, and 4 devices are cut off.");
    assert!(ask.notices(design.at(&marie).unwrap()), "she sits at one of them");
    let ask = Ask::new(&design, &[Key::Device(at(&document, "Till"))]).unwrap();
    assert!(ask.sentence(&design).starts_with("Nothing else stops"), "{}", ask.sentence(&design));
    let net = Net::new(&document);
    let node = net.named("dist-1").unwrap();
    let calm = Tale::calm(&net);
    let tale = Tale::happen(&net, Mishap::Coffee(node), 0., &calm);
    let said = words(&net, &tale, 60.);
    assert!(said.then.contains("he till, the printer") && !said.then.contains("Nothing"), "{}", said.then);
    assert!(!tale.goes_on(net.people[0].node, 60.));

    let mut some = 0;
    for (name, make) in nexmap_running::sizes::ALL.iter().filter(|s| !s.0.starts_with('8')) {
        let document = make();
        let (design, net) = (Design::new(&document), Net::new(&document));
        let calm = Tale::calm(&net);
        for (node, own) in net.nodes.iter().enumerate().take(120) {
            let Some(id) = own.device.clone() else { continue };
            let Some(ask) = Ask::new(&design, &[Key::Device(id)]) else { continue };
            let tale = Tale::happen(&net, Mishap::Coffee(node), 0., &calm);
            let ids = |all: Vec<Option<nexmap_model::Id>>| {
                let mut all: Vec<_> = all.into_iter().flatten().collect();
                all.sort();
                all
            };
            let lost = ask.cut.iter().chain(&ask.offline);
            let plan = ids(lost.map(|i| design.things[*i].key.device().cloned()).collect());
            let lost = tale.cut.iter().chain(&tale.offline);
            let rooms = ids(lost.map(|i| net.nodes[*i].device.clone()).collect());
            // What stands in the plan and in no room, such as a patch panel, is left out there.
            assert!(
                rooms.iter().all(|r| plan.contains(r) || design.at(&Key::Device(r.clone())).is_none()),
                "{name}: {}",
                own.name
            );
            let known = plan.iter().filter(|p| net.nodes.iter().any(|n| n.device.as_ref() == Some(p)));
            assert!(known.clone().all(|p| rooms.contains(p)), "{name}: {}", own.name);
            some += usize::from(!plan.is_empty());
        }
    }
    assert!(some > 20, "{some}");
}

/// Whoever says how much runs there says the same number: the plan, the rooms, the sentence of
/// the test and the count of the design. A machine inside a machine is a host.
#[test]
fn a_design_has_as_many_services_wherever_they_are_counted() {
    use nexmap_running::{net::Net, plan::Is};
    let mut folded = 0;
    for (name, make) in nexmap_running::sizes::ALL {
        let document = make();
        let tally = document.tally();
        assert_eq!(tally.services + tally.hosts, document.services.len(), "{name}");
        let design = Design::new(&document);
        assert_eq!(design.count(|is| *is == Is::Service), tally.services, "{name}");
        // The system of a machine is drawn as the machine, and is a host all the same.
        let hosts = design.things.iter().filter(|t| t.is == Is::Host).count();
        folded += hosts - design.count(|is| *is == Is::Host);
        assert_eq!(hosts, tally.hosts, "{name}");
        let net = Net::new(&document);
        assert_eq!(
            (0..net.nodes.len()).filter(|n| net.counts_as_service(*n)).count(),
            tally.services,
            "{name}"
        );
        let ask = Ask::new(&design, &[Key::Mains]).unwrap();
        let (now, later, on) = ask.count(&design);
        let planned = (0..design.things.len()).filter(|i| design.is_planned(*i) && !design.is_off(*i));
        let planned = planned.filter(|i| design.things[*i].is == Is::Service).count();
        assert_eq!(now + later + on + ask.unsure(&design) + planned, tally.services, "{name}");
    }
    assert!(folded > 1, "{folded}");
}

/// Of several cords one moves and the others stay, and what is tried in Rooms does the same.
#[test]
fn a_cord_moves_and_the_others_stay() {
    use nexmap_running::net::Net;
    let mut document = Document::new("Cords");
    let layer = document.layers.at(0).unwrap().id.clone();
    let [host, one, two] =
        [DeviceType::Server, DeviceType::Ups, DeviceType::Ups].map(|k| Device::new(k, 0., 0., layer.clone()));
    let [host_id, one_id, two_id] = [&host, &one, &two].map(|d| d.id.clone());
    [host, one, two].into_iter().for_each(|d| drop(document.devices.insert(d)));
    let now = |d: &Document| cords(d, &Net::new(d), &host_id);
    assert_eq!(now(&document), [None]);
    // The one in the wall is not lost when another is added.
    add_cord(&mut document, &host_id, Some(&one_id)).unwrap();
    assert_eq!(now(&document), [None, Some(one_id.clone())]);
    let net = Net::new(&document);
    let tried = net.moved(net.of(&host_id).unwrap(), net.of(&two_id).unwrap());
    plug(&mut document, &host_id, Some(&two_id)).unwrap();
    assert_eq!(now(&document), [Some(two_id.clone()), Some(one_id.clone())]);
    let from = |net: &Net| -> HashSet<usize> {
        let to = net.of(&host_id);
        net.leads.iter().filter(|l| l.power && Some(l.to) == to).map(|l| l.from).collect()
    };
    assert_eq!(from(&tried), from(&Net::new(&document)));
    assert!(plug(&mut document, &host_id, Some(&one_id)).is_err());
    assert!(plug(&mut document, &host_id, None).is_err(), "which of the two is not said");
    plug_cord(&mut document, &host_id, 1, None).unwrap();
    remove_cord(&mut document, &host_id, 0);
    assert_eq!(now(&document), [None]);
    assert!(add_cord(&mut document, &one_id, Some(&one_id)).is_err(), "round in a circle");
}

fn typed(text: &str) -> Document {
    let mut document = Document::new("Typed");
    drop(nexmap_running::typed::enter(&mut document, text));
    document
}

fn sits(document: &mut Document, who: &str, at: &str, needs: Vec<nexmap_model::Need>) {
    let devices = vec![device(document, at)];
    document.people.insert(Person { devices, needs, ..Person::new(who, PersonKind::Person) });
}

#[test]
fn a_need_that_can_be_missed_does_not_hide_that_somebody_is_cut_off() {
    let mut document = typed("Internet\nRouter\n core: switch\n  Desk computer\n  Printer");
    let printer = Target::device(device(&document, "Printer"));
    let optional = nexmap_model::Need { optional: Some(true), ..nexmap_model::Need::new(vec![printer]) };
    sits(&mut document, "Kim", "Desk computer", vec![optional]);
    let design = Design::new(&document);
    let ask = Ask::new(&design, &[key(&design, "core")]).unwrap();
    assert_eq!(ask.cut_at(at(&design, "Kim")), Some(0.));
    assert!(ask.notices(at(&design, "Kim")));
}

/// The line itself is no device, so of four that still run two are half.
#[test]
fn the_line_is_not_counted_among_what_is_left() {
    let document = typed("one: server\ntwo: router\nmiddle: laptop\nthree: switch\nfour: laptop\nInternet");
    let mut document = document;
    document.links.retain(|_| false);
    let all: Vec<Id> =
        ["one", "two", "middle", "three", "four", "Internet"].map(|n| device(&document, n)).into();
    let layer = document.layers.at(0).unwrap().id.clone();
    for pair in all.windows(2) {
        document.links.insert(Link::new(pair[0].clone(), pair[1].clone(), layer.clone()));
    }
    let design = Design::new(&document);
    let ask = Ask::new(&design, &[key(&design, "middle")]).unwrap();
    assert_eq!(ask.cut, Vec::<usize>::new());
    assert_eq!(ask.offline, [at(&design, "one"), at(&design, "two")]);
}

fn link(document: &mut Document, pairs: &[(&str, &str)]) {
    document.links.retain(|_| false);
    let layer = document.layers.at(0).unwrap().id.clone();
    for (a, b) in pairs {
        let (a, b) = (device(document, a), device(document, b));
        document.links.insert(Link::new(a, b, layer.clone()));
    }
}

/// Two switches with their computers, and a middle one between them.
fn two_floors() -> Document {
    let mut document = typed(
        "middle: switch\nup: switch\ndown: switch\nu1: server\nu2: server\nu3: server\nd1: server\nd2: server",
    );
    let ways = [("up", "u1"), ("up", "u2"), ("up", "u3"), ("down", "d1"), ("down", "d2")];
    link(&mut document, &[&[("middle", "up"), ("middle", "down")][..], &ways].concat());
    document
}

/// A network that falls apart is told as that. Nobody in either part is cut off.
#[test]
fn a_network_that_falls_apart_is_told_in_parts() {
    let document = two_floors();
    let design = Design::new(&document);
    let ask = Ask::new(&design, &[key(&design, "middle")]).unwrap();
    assert_eq!(
        ask.sentence(&design),
        "Nothing stops, but the network falls into 2 parts that cannot reach each other: 4 and 3 devices."
    );
    assert!(ask.cut.is_empty() && ask.offline.is_empty() && !ask.is_nothing(&design));
    let parts: Vec<Vec<&str>> =
        ask.falls.parts().map(|p| p.2.iter().map(|i| &*design.things[*i].name).collect()).collect();
    assert_eq!(parts, [vec!["up", "u1", "u2", "u3"], vec!["down", "d1", "d2"]]);
    let name = |i: usize| design.things[i].name.to_string();
    assert_eq!(ask.falls.detail(name).as_deref(), Some("up, u1 and 2 more; down, d1 and d2"));
    // Health counts the smaller part, and so does all that lists what carries the most.
    assert_eq!(ask.carries(&design).lost, 3);
    assert_eq!(ask.carries(&design).words(), "3 lose the network");
    // One that is alone is no part.
    let one = Ask::new(&design, &[key(&design, "down")]).unwrap();
    assert!(one.falls.is_none() && one.cut.len() == 2);
}

/// A second line, one in each part, may still join them.
#[test]
fn parts_with_a_line_each_may_reach_each_other_over_the_internet() {
    let mut document =
        typed("a: router\nb: router\nmiddle: switch\na1: server\nb1: server\nInternet\nOther: internet");
    let ways =
        [("Internet", "a"), ("Other", "b"), ("a", "a1"), ("b", "b1"), ("a", "middle"), ("middle", "b")];
    link(&mut document, &ways);
    let design = Design::new(&document);
    let ask = Ask::new(&design, &[key(&design, "middle")]).unwrap();
    assert_eq!(
        ask.sentence(&design),
        "Nothing stops, but the network falls into 2 parts that cannot reach each other, unless over the internet: 2 and 2 devices."
    );
}

#[test]
fn a_router_without_a_line_says_that_the_internet_is_not_drawn() {
    let mut document = typed("r: router\ns: switch\na: server\nb: server");
    link(&mut document, &[("r", "s"), ("s", "a"), ("s", "b")]);
    let design = Design::new(&document);
    let said = |name: &str| Ask::new(&design, &[key(&design, name)]).unwrap().sentence(&design);
    assert_eq!(
        said("r"),
        "Nothing else stops. 3 devices no longer reach a router. No internet line is drawn, so what that means for the internet is not known."
    );
    assert_eq!(
        Ask::new(&design, &[key(&design, "r")]).unwrap().carries(&design).words(),
        "3 reach no router"
    );
    assert!(!said("a").contains("internet"), "{}", said("a"));
}

/// An internet gateway is the way there by itself, also where no line is drawn.
#[test]
fn behind_an_internet_gateway_it_is_known_who_loses_the_internet() {
    let mut document = typed("r: router\ng: server\ns: switch\na: server\nb: server");
    link(&mut document, &[("g", "r"), ("r", "s"), ("s", "a"), ("s", "b")]);
    for kind in [DeviceType::InternetGateway, DeviceType::Modem] {
        let id = document.devices.iter().find(|d| d.name == "g").unwrap().id.clone();
        document.devices.update(id.as_str(), |d| d.device_type = kind);
        let design = Design::new(&document);
        let ask = Ask::new(&design, &[key(&design, "r")]).unwrap();
        assert_eq!(ask.sentence(&design), "Nothing stops, but 3 devices lose the way out of the network.");
    }
}

/// What runs on a cloud goes on when our line fails, and nobody here reaches it. The cloud is none of
/// our devices.
#[test]
fn what_runs_on_a_cloud_goes_on_out_of_reach() {
    let mut document = typed("Internet\nr: router\nc: cloud\n  Mail: service\na: server");
    for cloud in ["Internet", "r"] {
        link(&mut document, &[("Internet", "r"), (cloud, "c"), ("r", "a")]);
        let design = Design::new(&document);
        let ask = Ask::new(&design, &[key(&design, "Internet")]).unwrap();
        assert_eq!(ask.sentence(&design), "Nothing stops, but 2 devices are without internet.");
        assert_eq!(ask.notes(&design), ["Mail runs, but nobody here reaches it."]);
    }
}

/// Where the network falls apart, that tells who has lost whom, also when it was the only router.
#[test]
fn a_router_in_the_middle_is_told_by_the_parts_alone() {
    let mut document = typed("r: router\ns: switch\na: server\nt: switch\nb: server");
    link(&mut document, &[("r", "s"), ("s", "a"), ("r", "t"), ("t", "b")]);
    let design = Design::new(&document);
    let ask = Ask::new(&design, &[key(&design, "r")]).unwrap();
    assert_eq!(
        ask.sentence(&design),
        "Nothing stops, but the network falls into 2 parts that cannot reach each other: 2 and 2 devices. No internet line is drawn, so who loses the internet cannot be said."
    );
}

/// What is only planned may stop with something, and is told apart. It is never newly affected.
#[test]
fn what_is_only_planned_is_never_told_as_newly_affected() {
    let mut document =
        typed("s: switch\na: server\n  Web: service, needs Files\nb: server\nn: nas\n  Files: service");
    link(&mut document, &[("s", "a"), ("s", "b"), ("s", "n")]);
    let set = |document: &mut Document, name: &str| {
        let mut device = document.devices.iter().find(|d| d.name == name).unwrap().clone();
        device.status = Some(Lifecycle::Planned);
        document.devices.insert(device);
    };
    ["a", "b"].iter().for_each(|name| set(&mut document, name));
    let design = Design::new(&document);
    for stops in ["s", "n"] {
        let ask = Ask::new(&design, &[key(&design, stops)]).unwrap();
        let is_planned = |i: &usize| ["a", "b", "Web"].contains(&&*design.things[*i].name);
        let told = [&ask.cut, &ask.offline, &ask.strays].into_iter().flatten().filter(|i| is_planned(i));
        assert_eq!((told.count(), ask.dark(&design)), (0, 0), "{stops}: {}", ask.sentence(&design));
        // Files stops with the machine that it is on, and the planned service is not counted.
        assert_eq!(ask.count(&design).0, usize::from(stops == "n"), "{}", ask.sentence(&design));
    }
}

#[test]
fn a_service_without_a_place_is_no_reason_to_doubt_everything() {
    let mut document = typed("s: switch\na: server\nb: server\n  Wiki");
    link(&mut document, &[("s", "a"), ("s", "b")]);
    document.services.insert(Service::new("Lost"));
    let said = |document: &Document| {
        let design = Design::new(document);
        Ask::new(&design, &[key(&design, "a")]).unwrap().sentence(&design)
    };
    assert_eq!(
        said(&document),
        "Nothing else stops, as far as is written down. One service has no place, so nothing can be said about it."
    );
}

/// Gives every device and service of a design one status.
fn all_of_it(document: &Document, status: Lifecycle) -> Document {
    let mut out = document.clone();
    for id in document.devices.ids() {
        out.devices.update(id.as_str(), |d| d.status = Some(status.clone()));
    }
    for id in document.services.ids() {
        out.services.update(id.as_str(), |s| s.status = Some(status.clone()));
    }
    out
}

/// All that anybody is told of what stops with each thing, and of what carries the most.
fn told(document: &Document) -> Vec<String> {
    let design = Design::new(document);
    let ask = |i: usize| Ask::new(&design, &[design.things[i].key.clone()]);
    let mut out: Vec<String> = Vec::new();
    for ask in (0..design.things.len()).filter_map(ask) {
        out.push(ask.sentence(&design));
        out.extend(ask.notes(&design));
        out.extend(ask.timing(&design));
        out.extend(advice(&design, &ask));
        out.extend(ask.moments(&design).iter().map(|m| format!("{m:?}")));
        out.push(format!("{:?}", ask.back(&design)));
    }
    out.push(format!("{:?}", Weights::new(&design, &Arc::default()).unwrap().all));
    out
}

/// A design that is planned as a whole is asked about as it will be, and says so once. With one
/// device in use the rest is only planned.
#[test]
fn what_is_planned_as_a_whole_is_answered_as_it_will_be() {
    for document in [examples::home(), examples::office(), samples::home()] {
        let used = all_of_it(&document, Lifecycle::Active);
        let mut planned = all_of_it(&document, Lifecycle::Planned);
        assert_eq!(told(&used), told(&planned));
        let words = Design::new(&planned).planned_words();
        assert_eq!(
            words.as_deref(),
            Some("No device here is in use yet. This is how it will be once all that is planned is built.")
        );
        assert_eq!(Design::new(&used).planned_words(), None);
        // The provider's line is none of ours, whether it is there or not.
        let lines: Vec<Id> = planned
            .devices
            .iter()
            .filter(|d| matches!(d.device_type, DeviceType::Isp | DeviceType::Cloud))
            .map(|d| d.id.clone())
            .collect();
        for id in &lines {
            planned.devices.update(id.as_str(), |d| d.status = None);
        }
        assert_eq!(told(&used), told(&planned));
        assert_eq!(Design::new(&planned).planned_words(), words);
        let is_switch = |d: &&Device| d.device_type == DeviceType::Switch;
        let ours = planned.devices.iter().find(is_switch).unwrap().id.clone();
        planned.devices.update(ours.as_str(), |d| d.status = Some(Lifecycle::Active));
        let some = Design::new(&planned).planned_words().unwrap();
        assert!(some.ends_with(" planned devices are not counted."), "{some}");
    }
}

/// One part of a design in use and the other planned: whatever shows or counts what stops takes the
/// same devices and services, and no planned one is among them.
#[test]
fn what_is_only_planned_is_neither_drawn_as_stopped_nor_brought_back() {
    use nexmap_running::tale::{Mishap, Tale};
    let mut seen = 0;
    for (n, document) in [examples::office(), examples::home(), samples::home()].iter().enumerate() {
        for turn in 0..4 {
            let mut document = document.clone();
            for (i, id) in document.devices.ids().cloned().collect::<Vec<_>>().into_iter().enumerate() {
                if (i + turn) % 4 > 1 {
                    document.devices.update(id.as_str(), |d| d.status = Some(Lifecycle::Planned));
                }
            }
            for (i, id) in document.services.ids().cloned().collect::<Vec<_>>().into_iter().enumerate() {
                if (i + turn) % 5 == 0 {
                    document.services.update(id.as_str(), |s| s.status = Some(Lifecycle::Planned));
                }
            }
            let design = Design::new(&document);
            let all = 0..design.things.len();
            assert!(design.planned_words().is_some_and(|w| w.contains("not counted")), "{n} {turn}");
            for at in all.clone() {
                let ask = Ask::new(&design, &[design.things[at].key.clone()]).unwrap();
                let what = format!("{n} {turn} {}: {}", design.things[at].name, ask.sentence(&design));
                let is_drawn = |i: &usize| {
                    !ask.is_broken(*i) && !design.is_off(*i) && ask.end_in_use(&design, *i).is_finite()
                };
                let drawn: Vec<usize> = all.clone().filter(is_drawn).collect();
                assert!(drawn.iter().all(|i| !design.is_planned(*i)), "{what}");
                let back = ask.back(&design);
                assert!(back.iter().all(|i| is_drawn(i) || ask.is_broken(*i)), "{what}");
                let machines = drawn.iter().filter(|i| matches!(design.things[**i].is, Is::Machine(_)));
                assert_eq!(machines.count(), ask.dark(&design), "{what}");
                let (now, later, _) = ask.count(&design);
                let moments = ask.moments(&design);
                let sum = |of: &dyn Fn(&Moment) -> usize| moments.iter().map(of).sum::<usize>();
                assert_eq!(sum(&|m| m.services), now + later, "{what}");
                assert_eq!(sum(&|m| m.machines), ask.dark(&design), "{what}");
                seen += all.clone().filter(|i| ask.end(*i).is_finite() && design.is_planned(*i)).count();
            }
            // Rooms draws and tells by its own course.
            let net = &design.net;
            let calm = Tale::calm(net);
            let nodes = (1..net.nodes.len()).filter(|n| net.rest.up[*n]).map(Mishap::Coffee);
            for mishap in nodes.chain([Mishap::Outage]) {
                let tale = Tale::happen(net, mishap, 0., &calm);
                let stopped = tale.stopped(net, 1e6);
                let planned =
                    stopped.iter().filter(|(i, _)| design.thing_of(*i).is_some_and(|i| design.is_planned(i)));
                assert_eq!(planned.count(), 0, "{n} {turn} Rooms {mishap:?}");
            }
        }
    }
    assert!(seen > 100, "{seen}");
}

/// Whoever has lost what they use reads only what was there, and a machine that is only planned is
/// not where a service runs.
#[test]
fn nobody_misses_what_is_only_planned() {
    let mut document = typed("s: switch\na: server\n  Old\n  New\nb: server\n  Third\nd: laptop");
    let planned = |document: &mut Document, name: &str| {
        let id = service(document, name);
        document.services.update(id.as_str(), |s| s.status = Some(Lifecycle::Planned));
    };
    let one = |document: &Document, names: &[&str]| {
        nexmap_model::Need::new(names.iter().map(|n| Target::service(service(document, n))))
    };
    let (all, both) = (one(&document, &["New", "Old"]), one(&document, &["Third", "Old"]));
    sits(&mut document, "Kim", "d", vec![all]);
    sits(&mut document, "Lee", "d", vec![both]);
    let missed = |document: &Document, who: &str| {
        let design = Design::new(document);
        let ask = Ask::new(&design, &[key(&design, "a")]).unwrap();
        let person = at(&design, who);
        let names = ask.missed(&design, person).iter().map(|i| design.things[*i].name.to_string()).collect();
        (ask.end(person).is_finite(), names)
    };
    let names = |all: &[&str]| all.iter().map(|n| (*n).to_owned()).collect::<Vec<String>>();
    assert_eq!(missed(&document, "Kim"), (true, names(&["New", "Old"])));
    planned(&mut document, "New");
    assert_eq!(missed(&document, "Kim"), (true, names(&["Old"])));
    // The other one that would do goes on, and is only planned.
    planned(&mut document, "Third");
    assert_eq!(missed(&document, "Lee"), (true, names(&["Old"])));

    let id = service(&document, "Old");
    let hosts = ["b", "a"].map(|n| Target::device(device(&document, n)));
    document.services.update(id.as_str(), |s| s.runs_on = hosts.into());
    let on = |document: &Document| {
        let design = Design::new(document);
        design.things[design.runs_on(at(&design, "Old"))].name.to_string()
    };
    assert_eq!(on(&document), "b");
    let b = device(&document, "b");
    document.devices.update(b.as_str(), |d| d.status = Some(Lifecycle::Planned));
    assert_eq!(on(&document), "a");
}

/// Whether something goes on is no question while it is only planned, in the Plan and in Rooms. Where
/// all of it is planned it is one again.
#[test]
fn what_is_only_planned_is_not_named_among_what_is_not_known() {
    use nexmap_running::tale::{Mishap, Tale, words};
    let mut document = typed("s: switch\na: server\n  Web\nn: nas\n  Files");
    link(&mut document, &[("s", "a"), ("s", "n")]);
    let web = service(&document, "Web");
    let lost = Service::new("Lost");
    let need = nexmap_model::Need::new(vec![Target::service(lost.id.clone())]);
    document.services.update(web.as_str(), |s| s.needs = vec![need]);
    document.services.insert(lost);
    let said = |document: &Document| {
        let design = Design::new(document);
        let ask = Ask::new(&design, &[key(&design, "n")]).unwrap();
        let net = &design.net;
        let broken = net.of(&device(document, "n")).unwrap();
        let tale = Tale::happen(net, Mishap::Coffee(broken), 0., &Tale::calm(net));
        let which = ask.unsaid(&design).iter().flat_map(|u| u.which.clone()).collect::<Vec<_>>();
        let names: Vec<String> = which.iter().map(|i| design.things[*i].name.to_string()).collect();
        (names, ask.sentence(&design), words(net, &tale, 1e6).then)
    };
    let (names, plan, rooms) = said(&document);
    assert!(names.contains(&"Web".into()), "{names:?} {plan} / {rooms}");
    document.services.update(web.as_str(), |s| s.status = Some(Lifecycle::Planned));
    let (names, plan, rooms) = said(&document);
    assert!(!names.contains(&"Web".into()) && !plan.contains("Web") && !rooms.contains("Web"));
    let all = all_of_it(&document, Lifecycle::Planned);
    assert!(said(&all).0.contains(&"Web".into()), "{:?}", said(&all));
}

/// Health and Lifelines go by the same devices for what is planned: whether that is all of it, a
/// part, or none.
#[test]
fn what_is_planned_is_said_of_the_same_devices_beside_health() {
    use nexmap_running::net::{Planned, planned_in_health};
    let mut seen = [0; 3];
    for document in [examples::office(), examples::home(), samples::home(), samples::office()] {
        let ids: Vec<Id> = document.devices.ids().cloned().collect();
        for (every, other) in
            [(1, None), (2, None), (3, None), (5, None), (3, Some(Lifecycle::Decommissioned)), (999, None)]
        {
            let mut document = document.clone();
            for (i, id) in ids.iter().enumerate() {
                let status = if i % every == 0 { Some(Lifecycle::Planned) } else { other.clone() };
                document.devices.update(id.as_str(), |d| d.status = status);
            }
            // Everything is linked, so that Health counts all of it.
            let mut linked = document.clone();
            let is_own = |d: &&Device| !matches!(d.device_type, DeviceType::Isp | DeviceType::Cloud);
            let own: Vec<&Id> = document.devices.iter().filter(is_own).map(|d| &d.id).collect();
            for pair in own.windows(2) {
                let layer = document.layers.at(0).unwrap().id.clone();
                linked.links.insert(Link::new(pair[0].clone(), pair[1].clone(), layer));
            }
            let said = planned_in_health(&linked);
            let words = match Design::new(&linked).net.planned {
                Planned::Some(1) => Some("One planned device counts here".to_owned()),
                Planned::Some(n) => Some(format!("{n} planned devices count here")),
                _ => None,
            };
            seen[match Design::new(&linked).net.planned {
                Planned::None => 0,
                Planned::Some(_) => 1,
                Planned::All => 2,
            }] += 1;
            assert_eq!(said.is_some(), words.is_some(), "{said:?} {words:?}");
            assert!(said.unwrap_or_default().starts_with(&words.unwrap_or_default()));
        }
    }
    assert!(seen[1] > 5 && seen[2] > 2, "{seen:?}");
}

/// Up to three names, and then two with how many more there are.
#[test]
fn what_has_no_watts_is_named_where_a_strip_may_give_out() {
    for (count, names) in [
        (1, "n1 has"),
        (2, "n1 and n2 have"),
        (3, "n1, n2 and n3 have"),
        (4, "n1, n2 and 2 more have"),
        (5, "n1, n2 and 3 more have"),
    ] {
        let list: String = (1..=count).map(|n| format!("\nn{n}: nas")).collect();
        let mut document = typed(&format!("known: server{list}\nA: ups\nB: ups"));
        let all: Vec<Id> = document.devices.ids().cloned().collect();
        let of = |name: &str| device(&document, name);
        let (a, b, known) = (of("A"), of("B"), of("known"));
        for id in all.iter().filter(|id| **id != a && **id != b) {
            for strip in [&a, &b] {
                document.plugs.insert(nexmap_model::Plug::new(id.clone(), Some(strip.clone())));
            }
            document.devices.update(id.as_str(), |d| d.watts = (*id == known).then_some(10.));
        }
        for strip in [&a, &b] {
            document.devices.update(strip.as_str(), |d| {
                (d.look, d.rated_amps, d.rated_volts) = (Some("strip".into()), Some(1.), Some(120.));
            });
        }
        let said = why(&document, "A", "n1");
        assert_eq!(
            said,
            format!("What hangs on B may be too much for it, as {names} no watts written down.")
        );
    }
}

/// The number over the list is that of all it names: a strip that may give out is told by what hangs on
/// it, and has no row where nothing else is open for it.
#[test]
fn the_list_of_what_is_not_known_has_just_what_is_counted() {
    let mut document = typed("n: nas\nm: nas\nA: ups\nB: ups\nC: ups");
    let of = |name: &str| device(&document, name);
    let (n, m, a, b, c) = (of("n"), of("m"), of("A"), of("B"), of("C"));
    for (what, into) in [(&n, &a), (&n, &b), (&m, &c), (&b, &c)] {
        document.plugs.insert(nexmap_model::Plug::new(what.clone(), Some(into.clone())));
    }
    for strip in [&a, &b, &c] {
        document.devices.update(strip.as_str(), |d| {
            (d.look, d.rated_amps, d.rated_volts) = (Some("strip".into()), Some(1.), Some(120.));
        });
    }
    document.devices.update(n.as_str(), |d| d.watts = None);
    document.devices.update(m.as_str(), |d| d.watts = None);
    let design = Design::new(&document);
    let mut mixed = 0;
    for thing in 0..design.things.len() {
        let Some(ask) = Ask::new(&design, &[design.things[thing].key.clone()]) else { continue };
        let (stop, cut) = ask.open_things(&design);
        let mut told: Vec<usize> = stop.iter().chain(&cut).map(|o| o.0).collect();
        let mut named: Vec<usize> = ask.unsaid(&design).iter().flat_map(|u| u.which.clone()).collect();
        told.sort_unstable();
        named.sort_unstable();
        assert_eq!(told, named, "{}", design.things[thing].name);
        mixed += usize::from(ask.open(&design).0.len() > stop.len());
    }
    assert!(mixed > 0);
}

/// What is said of one thing where the answer about another is open.
fn why(document: &Document, asked: &str, about: &str) -> String {
    let design = Design::new(document);
    let ask = Ask::new(&design, &[key(&design, asked)]).unwrap();
    let thing = at(&design, about);
    let own = ask.unsaid(&design).into_iter().find(|u| u.which.contains(&thing));
    own.map(|u| u.words).unwrap_or_default()
}

/// A service on a machine uses one on the access point. How the two are joined is not drawn.
fn apart(links: &[(usize, usize)]) -> Document {
    let mut document = Document::new("Apart");
    let layer = document.layers.at(0).unwrap().id.clone();
    let kinds = [
        (DeviceType::Router, "Router 1"),
        (DeviceType::Router, "Router 2"),
        (DeviceType::AccessPoint, "AP"),
        (DeviceType::Server, "Server"),
    ];
    let ids: Vec<Id> = kinds
        .into_iter()
        .map(|(kind, name)| {
            let own = Device { name: name.into(), ..Device::new(kind, 0., 0., layer.clone()) };
            let id = own.id.clone();
            document.devices.insert(own);
            id
        })
        .collect();
    for (a, b) in links {
        document.links.insert(Link::new(ids[*a].clone(), ids[*b].clone(), layer.clone()));
    }
    let mut films = Service::new("Films");
    films.runs_on = vec![Target::device(ids[3].clone())];
    films.needs = vec![nexmap_model::Need::new([Target::device(ids[2].clone())])];
    document.services.insert(films);
    document
}

#[test]
fn no_cable_is_said_only_of_what_has_none() {
    // The access point has nothing, and then it has a router that is joined to nothing else.
    assert_eq!(why(&apart(&[(0, 3)]), "Router 1", "Films"), "No cable is drawn to AP.");
    let two = why(&apart(&[(0, 3), (0, 1)]), "Router 1", "Films");
    assert_eq!(two, "No cable is drawn to AP.");
    let document = apart(&[(0, 3), (1, 2)]);
    let words = why(&document, "Router 1", "Films");
    assert!(words.ends_with(" is not joined to the rest of the design."), "{words}");
    // It leads to a device that can be joined, as before.
    let design = Design::new(&document);
    let ask = Ask::new(&design, &[key(&design, "Router 1")]).unwrap();
    let place = design.things[ask.unsaid(&design)[0].at.unwrap()].key.clone();
    assert!(matches!(place, Key::Device(_)));
}

#[test]
fn what_is_joined_to_everything_lacks_only_the_way_out() {
    let mut document = apart(&[(0, 1), (1, 2), (1, 3)]);
    let id = service(&document, "Films");
    document.services.update(id.as_str(), |s| s.needs = vec![nexmap_model::Need::new([Target::internet()])]);
    let router = device(&document, "Router 1");
    document.devices.update(router.as_str(), |d| d.device_type = DeviceType::Switch);
    let other = device(&document, "Router 2");
    document.devices.update(other.as_str(), |d| d.device_type = DeviceType::Switch);
    assert_eq!(why(&document, "Router 1", "Films"), "How Server reaches the internet is not drawn.");
}

#[test]
fn a_service_without_a_place_is_what_is_not_written_down() {
    let mut document = apart(&[(0, 1), (0, 2), (0, 3)]);
    let id = service(&document, "Films");
    let mut under = Service::new("Containers");
    under.kind = Some("docker".into());
    let host = under.id.clone();
    document.services.insert(under);
    // The access point is joined to all there is. Where the containers run is what is open.
    document.services.update(id.as_str(), |s| s.runs_on = vec![Target::service(host.clone())]);
    assert_eq!(why(&document, "Router 1", "Films"), "Nobody has said where Containers runs.");
}

/// A server with two services, somebody who only looks after them, and who else there is.
fn kept(more: impl FnOnce(&mut Document, &Id)) -> Design {
    let mut document = Document::new("School");
    let layer = document.layers.at(0).unwrap().id.clone();
    let host = Device { name: "SRV-01".into(), ..Device::new(DeviceType::Server, 0., 0., layer) };
    let tom = Person { name: "Tom".into(), ..Person::new("Tom", PersonKind::Person) };
    for name in ["Files", "Print"] {
        let mut own = Service::new(name);
        own.runs_on = vec![Target::device(host.id.clone())];
        own.keepers = vec![tom.id.clone()];
        document.services.insert(own);
    }
    document.devices.insert(host);
    document.people.insert(tom);
    let files = service(&document, "Files");
    more(&mut document, &files);
    Design::new(&document)
}

/// Of somebody who only looks after services nobody knows whether they use them, so nothing says that
/// they notice nothing.
#[test]
fn whoever_only_looks_after_it_is_not_told_as_unharmed() {
    let design = kept(|_, _| {});
    let ask = Ask::new(&design, &[key(&design, "SRV-01")]).unwrap();
    assert_eq!(ask.notice_words(&design), "Not said who uses this.");
    assert!(ask.known_people(&design).is_empty(), "no dot beside anybody");
    assert_eq!(design.use_words(), "2 services. Not said who uses them.");
    let keepers = ask.keepers(&design);
    assert_eq!(keepers, [(at(&design, "Tom"), vec![at(&design, "Files"), at(&design, "Print")])]);
}

#[test]
fn what_is_known_of_the_others_is_said_beside_it() {
    let sales = |needs: bool| {
        kept(move |document, files| {
            let mut own = Person { size: Some(3), ..Person::new("Sales", PersonKind::Team) };
            if needs {
                own.needs = vec![nexmap_model::Need::new([Target::service(files.clone())])];
            } else {
                // At a device that goes on.
                let layer = document.layers.at(0).unwrap().id.clone();
                let desk = Device { name: "Desk".into(), ..Device::new(DeviceType::EndUser, 0., 0., layer) };
                own.devices = vec![desk.id.clone()];
                document.devices.insert(desk);
            }
            // Whoever is in the team needs to say nothing.
            let member = Person { teams: vec![own.id.clone()], ..Person::new("Kim", PersonKind::Person) };
            document.people.insert(own);
            document.people.insert(member);
        })
    };
    let design = sales(true);
    let ask = Ask::new(&design, &[key(&design, "SRV-01")]).unwrap();
    assert_eq!(ask.notice_words(&design), "3 people notice. Not said what one other uses.");
    assert_eq!(ask.known_people(&design), [at(&design, "Sales")]);
    let design = sales(false);
    let ask = Ask::new(&design, &[key(&design, "SRV-01")]).unwrap();
    assert_eq!(
        ask.notice_words(&design),
        "Nobody notices, as far as is written down. Not said what one other uses."
    );
}

/// A rack with a strip and a switch whose ports are of this kind, and a phone on its second port.
fn with_phone(kinds: [&str; 2]) -> Document {
    let mut document = Document::new("Shop");
    let layer = document.layers.at(0).unwrap().id.clone();
    document.racks.insert(Rack { id: "r".into(), ..Rack::new("Cabinet", 12) });
    let port = |id: &str, name: &str, kind: &str| Interface {
        id: id.into(),
        kind: (!kind.is_empty()).then(|| kind.to_owned()),
        ..Interface::new(name)
    };
    let mut add = |id: &str, kind: DeviceType, ru: Option<u32>, ports: Vec<Interface>| {
        let own = Device::new(kind, 0., 0., layer.clone());
        let rack_id = ru.map(|_| "r".into());
        document.devices.insert(Device {
            id: id.into(),
            name: id.into(),
            interfaces: ports,
            rack_id,
            ru: ru.map(|n| n as _),
            ..own
        });
    };
    let outlets = (1..=4).map(|n| port(&format!("o{n}"), &format!("C13-{n}"), "C13")).collect();
    add("strip", DeviceType::Ups, Some(1), outlets);
    let ports = kinds.iter().enumerate().map(|(n, k)| port(&format!("s{n}"), &format!("Gi{n}"), k));
    add("switch", DeviceType::Switch, Some(5), ports.collect());
    add("phone", DeviceType::IpPhone, None, vec![port("lan", "LAN", "")]);
    document.devices.update("strip", |d| d.look = Some("strip".into()));
    let at = |device: &str, port: &str| PortRef { device_id: device.into(), iface_id: port.into() };
    document.rack_cables.insert(RackCable::new(at("switch", "s1"), at("phone", "lan"), "#3366cc"));
    document
}

/// What the phone has its power from, as Lifelines draws it.
fn feeds_of_phone(document: &Document) -> Vec<String> {
    let net = nexmap_running::net::Net::new(document);
    let phone = net.of(&"phone".into()).unwrap();
    let leads = net.leads.iter().filter(|l| l.power && l.to == phone);
    leads.map(|l| net.nodes[l.from].name.clone()).collect()
}

/// A wall socket is a way out for what is taken to live on its network cable, and one step. Where it
/// is in one already, that is said, and never nothing.
#[test]
fn a_phone_can_be_put_in_a_wall_socket() {
    use nexmap_running::plan::{cords, plug};
    let mut document = with_phone(["", ""]);
    let wall = |d: &Document| cords(d, &nexmap_running::net::Net::new(d), &"phone".into());
    assert_eq!(feeds_of_phone(&document), ["switch"]);
    plug(&mut document, &"phone".into(), None).unwrap();
    assert_eq!(wall(&document), [None]);
    assert!(nexmap_rack::poe::unfed(&document).is_empty(), "the racks know it too");
    assert!(plug(&mut document, &"phone".into(), None).is_err());
    // From a strip it goes to the wall as well, and not back on the cable.
    plug(&mut document, &"phone".into(), Some(&"strip".into())).unwrap();
    plug(&mut document, &"phone".into(), None).unwrap();
    assert_eq!(wall(&document), [None]);
}

/// Where the racks say that the port gives no power, Lifelines does not say that it does.
#[test]
fn a_port_without_poe_gives_no_power_here_either() {
    let mut document = with_phone(["RJ45 PoE", "RJ45"]);
    document.devices.update("switch", |d| d.model = Some("CX 24G PoE".into()));
    assert_eq!(nexmap_rack::poe::unfed(&document).len(), 1);
    assert!(feeds_of_phone(&document).is_empty(), "{:?}", feeds_of_phone(&document));
    let design = Design::new(&document);
    let phone = at(&design, "phone");
    assert!(design.is_dark(phone));
    let words = design.off_words(phone).unwrap();
    assert_eq!(words, "It has no power, because switch gives it none over the cable (PoE).");
    // The port that gives it is another matter.
    document.devices.update("switch", |d| d.interfaces[1].kind = Some("RJ45 PoE".into()));
    assert_eq!(feeds_of_phone(&document), ["switch"]);
}

/// The outlets that the racks have given away are not free, drawn or not.
#[test]
fn an_outlet_with_a_rack_cord_in_it_is_taken() {
    use nexmap_running::plan::{outlets, plug, plug_outlet};
    let mut document = with_phone(["", ""]);
    let has = |d: &Document| -> Vec<Option<Id>> {
        outlets(d, &"strip".into()).into_iter().map(|(_, _, has)| has).collect()
    };
    let planned = has(&document);
    assert_eq!(planned.iter().flatten().collect::<Vec<_>>(), [&Id::from("switch")], "{planned:?}");
    let taken = outlets(&document, &"strip".into()).into_iter().find(|o| o.2.is_some()).unwrap();
    plug(&mut document, &"phone".into(), Some(&"strip".into())).unwrap();
    assert!(plug_outlet(&mut document, &"phone".into(), &taken.0).is_err());
    let free = outlets(&document, &"strip".into()).into_iter().find(|o| o.2.is_none()).unwrap();
    plug_outlet(&mut document, &"phone".into(), &free.0).unwrap();
    let now = outlets(&document, &"strip".into()).into_iter().find(|o| o.0 == free.0).unwrap();
    assert_eq!(now.2, Some("phone".into()));
    // One that somebody has drawn.
    document.devices.update("switch", |d| {
        d.interfaces.push(Interface { id: "psu".into(), kind: Some("C14".into()), ..Interface::new("PSU") });
    });
    let last = PortRef { device_id: "strip".into(), iface_id: "o4".into() };
    let psu = PortRef { device_id: "switch".into(), iface_id: "psu".into() };
    document.rack_cables.insert(RackCable::new(last, psu, "#3366cc"));
    assert_eq!(has(&document)[3], Some("switch".into()));
}
