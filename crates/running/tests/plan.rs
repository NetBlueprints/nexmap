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
    assert_eq!(&*design.things[weights.all[0].0].name, "Wall sockets");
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
        cut::Ways,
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
    let ask = Ask::whole(&design, &[Key::Device(at(&document, "dist-1"))]).unwrap();
    // The camera has its power from the switch.
    assert_eq!(ask.sentence(&design), "One device stops with it, and 4 devices are cut off.");
    assert!(ask.notices(design.at(&marie).unwrap()), "she sits at one of them");
    let ask = Ask::whole(&design, &[Key::Device(at(&document, "Till"))]).unwrap();
    assert!(ask.sentence(&design).starts_with("Nothing else stops"), "{}", ask.sentence(&design));
    let net = Net::new(&document);
    let node = net.named("dist-1").unwrap();
    let calm = Tale::calm(&net);
    let tale = Tale::happen(&net, Mishap::Coffee(node), 0., &calm).and_cut(&net, &Ways::new(&document));
    let said = words(&net, &tale, 60.);
    assert!(said.then.contains("he till, the printer") && !said.then.contains("Nothing"), "{}", said.then);
    assert!(!tale.goes_on(net.people[0].node, 60.));

    let mut some = 0;
    for (name, make) in nexmap_running::sizes::ALL.iter().filter(|s| !s.0.starts_with('8')) {
        let document = make();
        let (design, net, ways) = (Design::new(&document), Net::new(&document), Ways::new(&document));
        let calm = Tale::calm(&net);
        for (node, own) in net.nodes.iter().enumerate().take(120) {
            let Some(id) = own.device.clone() else { continue };
            let Some(ask) = Ask::new(&design, &[Key::Device(id)]) else { continue };
            let ask = ask.and_cut(&design, &ways);
            let tale = Tale::happen(&net, Mishap::Coffee(node), 0., &calm).and_cut(&net, &ways);
            let ids = |all: Vec<Option<nexmap_model::Id>>| {
                let mut all: Vec<_> = all.into_iter().flatten().collect();
                all.sort();
                all
            };
            let plan = ids(ask.cut.iter().map(|i| design.things[*i].key.device().cloned()).collect());
            let rooms = ids(tale.cut.iter().map(|i| net.nodes[*i].device.clone()).collect());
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
        assert_eq!(now + later + on, tally.services, "{name}");
    }
    assert!(folded > 1, "{folded}");
}

#[test]
fn a_no_is_forgotten_when_there_is_such_a_need_after_all() {
    let mut document = Document::new("Shop");
    let words = ["database", "mail-server", "a-later-kind"].map(str::to_owned).to_vec();
    let store = Service { kind: Some("postgresql".into()), ..Service::new("Store") };
    let shop = Service { not_needed: words.clone(), ..Service::new("Shop") };
    let (store, shop) = {
        let ids = (store.id.clone(), shop.id.clone());
        document.services.extend([store, shop]);
        ids
    };
    let left = |document: &mut Document, needs: Vec<nexmap_model::Need>| {
        document.services.update(shop.as_str(), |s| (s.needs, s.not_needed) = (needs, words.clone()));
        settle(document);
        document.services.get(shop.as_str()).unwrap().not_needed.clone()
    };
    assert_eq!(left(&mut document, vec![]), words);
    // Drawn by hand, it does not say what it is for.
    let drawn = nexmap_model::Need::new([Target::service(store)]);
    assert_eq!(left(&mut document, vec![drawn.clone()]), words[1..]);
    // NexMap only thinks so.
    let suggested = nexmap_model::Need { suggested: Some(true), ..drawn };
    assert_eq!(left(&mut document, vec![suggested]), words);
    let open = nexmap_model::Need { role: Some("mail-server".into()), ..nexmap_model::Need::new([]) };
    assert_eq!(left(&mut document, vec![open]), [words[0].clone(), words[2].clone()]);
}
