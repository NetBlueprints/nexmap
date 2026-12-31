//! Services, people and plugs: how they are kept, repaired and taken out.

#![allow(clippy::unwrap_used)]

use std::collections::HashSet;

use nexmap_model::*;
use serde_json::{Value, json};

fn gear(doc: &mut Document, name: &str) -> Id {
    let layer = doc.layers.at(0).unwrap().id.clone();
    let device = Device { name: name.into(), ..Device::new(DeviceType::Server, 0., 0., layer) };
    let id = device.id.clone();
    doc.devices.insert(device);
    id
}

fn service(doc: &mut Document, name: &str, on: Vec<Target>, needs: Vec<Vec<Target>>) -> Id {
    let made = Service {
        runs_on: on,
        needs: needs.into_iter().map(Need::new).collect(),
        kind: Some(name.to_lowercase()),
        ..Service::new(name)
    };
    let id = made.id.clone();
    doc.services.insert(made);
    id
}

fn set(ids: &[&Id]) -> HashSet<Id> {
    ids.iter().map(|id| (*id).clone()).collect()
}

fn names(doc: &Document, ids: &[Id]) -> Vec<String> {
    ids.iter().map(|id| doc.services.get(id.as_str()).unwrap().name.clone()).collect()
}

/// A host with a virtual machine, a container in it, and a service that can move.
struct House {
    doc: Document,
    host: Id,
    spare: Id,
    vm: Id,
    dns: Id,
    dns2: Id,
    films: Id,
}

fn house() -> House {
    let mut doc = Document::new("House");
    let (host, spare) = (gear(&mut doc, "Host"), gear(&mut doc, "Spare"));
    let d = |id: &Id| Target::device(id.clone());
    let s = |id: &Id| Target::service(id.clone());
    let vm = service(&mut doc, "VM", vec![d(&host)], vec![]);
    let docker = service(&mut doc, "Docker", vec![s(&vm)], vec![]);
    let dns = service(&mut doc, "DNS", vec![s(&docker)], vec![]);
    let dns2 = service(&mut doc, "DNS-2", vec![d(&spare)], vec![]);
    let films = service(&mut doc, "Films", vec![d(&host), d(&spare)], vec![vec![s(&dns), s(&dns2)]]);
    doc.people.insert(Person {
        needs: vec![Need::new([s(&dns)]), Need::new([Target::internet()])],
        devices: vec![host.clone()],
        ..Person::new("Sam", PersonKind::Person)
    });
    doc.plugs.insert(Plug::new(host.clone(), Some(spare.clone())));
    House { doc, host, spare, vm, dns, dns2, films }
}

#[test]
fn a_design_is_written_in_the_new_format_only_when_it_holds_something_new() {
    let format = |doc: &Document| {
        let file: Value = serde_json::from_str(&to_json(doc).unwrap()).unwrap();
        (file["schemaVersion"].as_u64().unwrap(), file["minReader"].as_u64())
    };
    let mut doc = Document::new("Plain");
    gear(&mut doc, "Host");
    assert_eq!(format(&doc), (8, None));
    for with in [
        Document { services: [Service::new("DNS")].into_iter().collect(), ..doc.clone() },
        Document { people: [Person::new("Sam", PersonKind::Person)].into_iter().collect(), ..doc.clone() },
        Document { plugs: [Plug::new("x".into(), None)].into_iter().collect(), ..doc.clone() },
    ] {
        // 0.3.0 to 0.5.0 open it and keep all of it. 0.1.0 and 0.2.0 refuse it.
        assert_eq!(format(&with), (12, Some(8)));
        assert_eq!(load(to_json(&with).unwrap().as_bytes()).unwrap().document, with);
    }
}

#[test]
fn what_runs_on_what_is_found_however_deep() {
    let House { doc, host, spare, vm, dns, dns2, films } = house();
    let running = Running::new(&doc);
    let on: Vec<(usize, &str)> = running.all_on(&host).iter().map(|(n, s)| (*n, s.name.as_str())).collect();
    assert_eq!(on, [(0, "VM"), (1, "Docker"), (2, "DNS"), (0, "Films")]);
    assert_eq!(running.on_device(&spare)[0].id, dns2);
    assert_eq!(running.on_service(&vm).len(), 1);
    assert_eq!(running.machine(&dns).unwrap().id, host);
    assert_eq!(running.way_down(&dns).len(), 3);
    assert_eq!(running.machine(&films).unwrap().id, host);
    assert!(running.loose().is_empty());
}

#[test]
fn taking_out_a_machine_says_what_goes_and_takes_no_more() {
    let House { mut doc, host, spare, dns, dns2, films, .. } = house();
    let gone = set(&[&host]);
    let with = doc.goes_with(&gone, &HashSet::new());
    // Films moves to the spare, so it stays.
    assert_eq!(names(&doc, &with.services), ["VM", "Docker", "DNS"]);
    assert_eq!(
        with.words(&doc).unwrap(),
        "VM, Docker and DNS go with it. Films and Sam need something that goes."
    );
    let before = doc.clone();
    let mut editor = Editor::new(doc.clone());
    editor.edit("Delete", |d| d.remove_devices(&gone));
    doc = editor.document().clone();
    assert_eq!(doc.services.ids().collect::<Vec<_>>(), [&dns2, &films]);
    let film = doc.services.get(films.as_str()).unwrap();
    assert_eq!(film.runs_on, [Target::device(spare)]);
    assert_eq!(film.needs[0].any_of, [Target::service(dns2)]);
    // Nothing fills it now, but what it was for is still known.
    let sam = doc.people.at(0).unwrap();
    assert_eq!((sam.needs.len(), sam.needs[0].role.as_deref()), (2, Some("dns")));
    assert!(sam.needs[0].any_of.is_empty() && sam.devices.is_empty());
    assert!(doc.plugs.is_empty());
    assert!(Running::new(&doc).loose().iter().all(|l| l.end == LooseEnd::Need));
    assert!(!doc.services.contains(dns.as_str()));
    editor.undo();
    assert_eq!(*editor.document(), before);
    assert_eq!(editor.undo_label(), None);
}

#[test]
fn a_strip_that_goes_leaves_its_plugs_in_the_wall() {
    let House { mut doc, spare, .. } = house();
    doc.remove_devices(&set(&[&spare]));
    assert_eq!(doc.plugs.at(0).unwrap().into_id, None);
}

#[test]
fn people_go_without_leaving_their_names_behind() {
    let House { mut doc, vm, .. } = house();
    let team = Person::new("Desk", PersonKind::Team);
    let id = team.id.clone();
    doc.people.insert(team);
    let sam = doc.people.at(0).unwrap().id.clone();
    doc.people.update(sam.as_str(), |p| p.teams.push(id.clone()));
    doc.services.update(vm.as_str(), |s| s.keepers.push(id.clone()));
    doc.remove_people(&set(&[&id]));
    assert!(doc.services.get(vm.as_str()).unwrap().keepers.is_empty());
    assert!(doc.people.at(0).unwrap().teams.is_empty());
}

#[test]
fn nothing_can_be_made_to_run_on_itself() {
    let House { doc, host, vm, dns, .. } = house();
    let on = |a: &Id, b: &Id| doc.can_run_on(a, &Target::service(b.clone()));
    assert!(!on(&vm, &dns) && !on(&vm, &vm));
    assert!(on(&dns, &vm));
    assert!(doc.can_run_on(&vm, &Target::device(host)));
    assert!(!doc.can_run_on(&vm, &Target::device("gone".into())));
}

#[test]
fn a_file_that_goes_round_in_circles_or_points_at_nothing_does_no_harm() {
    let on = |id: &str| json!([{"kind": "service", "id": id}]);
    let file = json!({
        "schemaVersion": 12, "minReader": 8, "madeWith": "nexmap-desktop", "project": {"id": "p", "name": "P"},
        "layers": [{"id": "l", "name": "L", "visible": true, "locked": false, "order": 0}],
        "devices": [], "links": [],
        "services": [
            {"id": "a", "name": "A", "runsOn": on("b")},
            {"id": "b", "name": "B", "runsOn": on("a")},
            {"id": "c", "name": "C", "runsOn": on("a")},
            {"id": "d", "name": "D", "runsOn": on("d")},
            {"id": "e", "name": "E", "runsOn": on("nowhere"),
             "needs": [{"id": "n", "anyOf": [{"kind": "device", "id": "gone"}]}]},
        ],
        "plugs": [{"id": "x", "deviceId": "gone"}],
    });
    let loaded = load(file.to_string().as_bytes()).unwrap();
    // It may be mended by the person, so nothing is taken out.
    assert_eq!(loaded.repairs, Vec::<String>::new());
    let mut doc = loaded.document;
    let running = Running::new(&doc);
    let found: Vec<(String, LooseEnd)> =
        running.loose().into_iter().map(|l| (l.owner.to_string(), l.end)).collect();
    use LooseEnd::*;
    let expected = [("a", Loop), ("b", Loop), ("d", Loop), ("e", RunsOn), ("e", Need), ("x", Plug)];
    assert_eq!(found, expected.map(|(id, end)| (id.to_owned(), end)));
    assert!(running.machine(&"c".into()).is_none());
    assert!(!running.way_down(&"a".into()).is_empty());
    let saved: Value = serde_json::from_str(&to_json(&doc).unwrap()).unwrap();
    assert_eq!(saved["services"], file["services"]);
    doc.remove_services(&set(&[&"a".into()]));
    // Both ran on it in the end.
    assert_eq!(doc.services.ids().map(Id::as_str).collect::<Vec<_>>(), ["d", "e"]);
}

#[test]
fn damaged_services_are_mended_and_counted() {
    let file = json!({
        "schemaVersion": 12, "madeWith": "nexmap-desktop", "project": {"id": "p", "name": "P"},
        "layers": [{"id": "l", "name": "L", "visible": true, "locked": false, "order": 0}],
        "devices": [], "links": [],
        "services": [
            7,
            {"id": "a", "name": "A", "pictureId": 5, "keepers": ["x", 3],
             "runsOn": [{"kind": "device", "id": "h", "weight": 2}, "h", {"id": "h"}, {"kind": "moon", "id": "m"}],
             "ports": [{"id": "p", "port": 70000, "protocol": "sctp"}, {"id": "p", "port": "53"}, {"port": 80.5}],
             "needs": [{"anyOf": 5, "atLeast": 0}, null]},
        ],
        "people": [{"id": "s", "devices": "h"}, []],
        "plugs": [{"id": "no"}, {"deviceId": "h", "intoId": ""}],
    });
    let loaded = load(file.to_string().as_bytes()).unwrap();
    let doc = &loaded.document;
    let a = doc.services.get("a").unwrap();
    assert_eq!((a.picture_id.as_ref().map(Id::as_str), a.keepers.len()), (Some("5"), 1));
    // What a later version means by the moon is its own business.
    assert_eq!(a.runs_on.len(), 2);
    assert_eq!(a.runs_on[0].other["weight"], 2);
    assert_eq!(a.ports.iter().map(|p| p.port).collect::<Vec<_>>(), [None, Some(53), None]);
    assert_eq!(a.ports[0].protocol, Some(Protocol::Other("sctp".into())));
    assert_ne!(a.ports[0].id, a.ports[1].id);
    assert_eq!((a.needs.len(), a.needs[0].at_least), (1, Some(1)));
    assert_eq!((doc.people.len(), doc.plugs.len()), (1, 1));
    assert_eq!(doc.people.at(0).unwrap().kind, PersonKind::Person);
    let told = loaded.repairs.join("; ");
    for part in ["2 references ", "1 service ", "1 person ", "1 plug ", "1 need "] {
        assert!(told.contains(part), "{part}: {told}");
    }
    let again = load(to_json(doc).unwrap().as_bytes()).unwrap();
    assert_eq!((again.document == *doc, again.repairs.len()), (true, 0));
}

#[test]
fn an_older_app_that_deletes_a_device_leaves_a_file_that_opens() {
    // 0.3.0 to 0.5.0 keep the services as they are, and know nothing of what they run on.
    let House { doc, host, films, .. } = house();
    let mut file: Value = serde_json::from_str(&to_json(&doc).unwrap()).unwrap();
    file["devices"].as_array_mut().unwrap().retain(|d| d["id"] != host.as_str());
    let loaded = load(file.to_string().as_bytes()).unwrap();
    assert_eq!(loaded.repairs, Vec::<String>::new());
    assert_eq!(loaded.document.services.len(), doc.services.len());
    let running = Running::new(&loaded.document);
    assert_eq!(running.machine(&films).unwrap().name, "Spare");
    assert_eq!(running.apart().len(), 1);
}

#[test]
fn thousands_of_services_are_taken_out_at_once() {
    let mut doc = Document::new("Large");
    let host = gear(&mut doc, "Host");
    let mut on = Target::device(host.clone());
    for n in 0..8000 {
        let id = service(&mut doc, &format!("S{n}"), vec![on.clone()], vec![]);
        // One long stack, as deep as it can be.
        on = Target::service(id);
    }
    let from = std::time::Instant::now();
    assert_eq!(Running::new(&doc).all_on(&host).len(), 8000);
    assert!(Running::new(&doc).loose().is_empty());
    doc.remove_devices(&set(&[&host]));
    assert!(doc.services.is_empty());
    assert!(from.elapsed().as_secs() < 5, "{:?}", from.elapsed());
}

/// Three services with names of a table that nobody has explained yet.
fn with_open_names() -> Document {
    let mut doc = Document::new("Shop");
    let host = Device::new(DeviceType::Server, 0., 0., Id::new());
    doc.devices.insert(host);
    let open = |name: &str| Need { named: Some(name.into()), ..Need::new([]) };
    for (name, needs, on) in [
        ("Shop", vec![open("mail server"), open("A/B")], None),
        ("Desk", vec![open("Mail Server")], Some("old box")),
        ("Mail", vec![open("mail server")], Some("old box")),
    ] {
        let own =
            Service { id: name.into(), needs, runs_on_named: on.map(str::to_owned), ..Service::new(name) };
        doc.services.insert(own);
    }
    doc
}

fn named<'a>(doc: &'a Document, id: &str) -> &'a Service {
    doc.services.get(id).unwrap()
}

#[test]
fn an_answer_takes_the_place_of_a_name_wherever_it_is_open() {
    let mut doc = with_open_names();
    let names: Vec<(String, usize)> = doc
        .open_names()
        .into_iter()
        .map(|own| {
            let n = own.waiting().len();
            (own.name, n)
        })
        .collect();
    assert_eq!(names, [("mail server".to_owned(), 3), ("old box".to_owned(), 2), ("A/B".to_owned(), 1)]);
    assert_eq!(
        doc.open_words().unwrap(),
        "Nobody has said yet what “mail server”, “old box” and 1 more are, which 3 services need or run on."
    );
    let mail = [Target::service("Mail".into())];
    assert!(doc.answer_name("mail server", &mail, false).is_empty());
    assert_eq!(named(&doc, "Shop").needs[0].any_of, mail);
    assert!(named(&doc, "Mail").needs.is_empty(), "nothing needs itself");
    // Mail cannot run on itself, and Desk can.
    assert_eq!(doc.answer_name("OLD BOX", &mail, false), [Id::from("Mail")]);
    assert_eq!(named(&doc, "Desk").runs_on, mail);
    assert_eq!(named(&doc, "Mail").open_place(), Some("old box"));
    doc.forget_name("old box");
    let host = Target::device(doc.devices.iter().next().unwrap().id.clone());
    let [mail] = mail;
    doc.answer_name("A/B", &[mail, host], true);
    // Mail is needed already, so only the other is new.
    assert_eq!(named(&doc, "Shop").needs.len(), 2);
    assert_eq!((doc.open_names(), doc.open_words()), (Vec::new(), None));
}

#[test]
fn a_name_counts_for_nothing_beside_an_answer() {
    let mut doc = with_open_names();
    let host = Target::device(doc.devices.iter().next().unwrap().id.clone());
    // As an older version leaves it, which does not know of names.
    doc.services.update("Desk", |s| {
        s.runs_on = vec![host.clone()];
        s.needs[0].any_of = vec![host.clone()];
    });
    assert_eq!((named(&doc, "Desk").open_place(), named(&doc, "Desk").needs[0].open_name()), (None, None));
    doc.settle_names();
    let desk = named(&doc, "Desk");
    assert_eq!((&desk.runs_on_named, &desk.needs[0].named), (&None, &None));
    assert_eq!(named(&doc, "Shop").needs[0].open_name(), Some("mail server"), "the others stay open");
    let bare = doc.without_own_words().unwrap();
    assert!(bare.open_names().is_empty() && bare.without_own_words().is_none());
}

#[test]
fn what_a_table_said_is_kept_in_the_newest_format() {
    let mut doc = with_open_names();
    doc.services.update("Desk", |s| {
        s.start_order = Some(StartOrder::from("after lunch"));
        s.priority = Some("P2".into());
    });
    let format = |doc: &Document| {
        let file: Value = serde_json::from_str(&to_json(doc).unwrap()).unwrap();
        file["schemaVersion"].as_u64().unwrap()
    };
    assert_eq!(format(&doc), 15);
    assert_eq!(load(to_json(&doc).unwrap().as_bytes()).unwrap().document, doc);
    assert_eq!(named(&doc, "Desk").start_order.as_ref().unwrap().as_str(), "after lunch");
    // Without any of it, older versions may have the design.
    for id in ["Shop", "Desk", "Mail"] {
        doc.services.update(id, |s| {
            (s.start_order, s.priority, s.runs_on_named) = (None, None, None);
            s.needs.clear();
        });
    }
    assert_eq!(format(&doc), 12);
}

#[test]
fn what_to_do_when_something_is_gone_is_kept_within_bounds() {
    let mut doc = Document::new("Shop");
    let host = gear(&mut doc, "Host");
    let desk = service(&mut doc, "Desk", vec![], vec![]);
    let format = |doc: &Document| {
        let file: Value = serde_json::from_str(&to_json(doc).unwrap()).unwrap();
        file["schemaVersion"].as_u64().unwrap()
    };
    assert_eq!(format(&doc), 12);
    doc.services.update(desk.as_str(), |s| s.not_needed = vec!["mail-server".into(), "a-later-kind".into()]);
    assert_eq!(format(&doc), 15);
    doc.services.update(desk.as_str(), |s| s.not_needed.clear());
    doc.devices.update(host.as_str(), |d| {
        d.workaround = Some("Use the printer in the hall".into());
        d.steps = ["Switch it off", " ", "Switch it on"].map(str::to_owned).into();
    });
    assert_eq!(format(&doc), 15);
    // A step that is still empty is in the window, and in no file.
    let mut file: Value = serde_json::from_str(&to_json(&doc).unwrap()).unwrap();
    assert_eq!(file["devices"][0]["steps"], json!(["Switch it off", "Switch it on"]));

    let many: Vec<Value> = (0..60).map(|n| json!("é".repeat(400 + n * 10))).chain([json!(7)]).collect();
    file["devices"][0]["steps"] = many.into();
    file["services"][0]["steps"] = json!("none");
    let read = load(file.to_string().as_bytes()).unwrap();
    let steps = &read.document.devices.get(host.as_str()).unwrap().steps;
    assert_eq!(steps.len(), MOST_STEPS);
    assert!(steps.iter().all(|s| s.chars().count() <= LONGEST_STEP));
    assert!(read.document.services.get(desk.as_str()).unwrap().steps.is_empty());
    assert!(read.repairs.iter().any(|r| r.contains("10 steps of what to do")), "{:?}", read.repairs);
    assert!(
        doc.without_own_words().unwrap().devices.iter().all(|d| d.workaround.is_none() && d.steps.is_empty())
    );
}

#[test]
fn a_password_among_the_steps_is_found_and_taken_out() {
    let mut doc = Document::new("Shop");
    let desk = service(&mut doc, "Desk", vec![], vec![]);
    doc.services.update(desk.as_str(), |s| {
        s.steps = vec!["Open the door".into(), "password: Tr0ub4dor&3".into()];
        s.workaround = Some("Ask at the desk, password: Tr0ub4dor&3".into());
    });
    assert_eq!(doc.secrets(Care::Plain).len(), 2);
    let clean = to_json(&doc.without_secrets(Care::Plain)).unwrap();
    assert!(
        !clean.contains("Tr0ub4dor") && clean.contains("Open the door") && clean.contains("Ask at the desk")
    );
}

#[test]
fn what_is_deleted_is_still_named_where_it_is_needed() {
    let mut doc = Document::new("Office");
    let nas = gear(&mut doc, "NAS");
    let [licence, proxy, plain] = ["Licence server", "Proxy", "Plain"].map(|name| {
        let made = Service::new(name);
        let id = made.id.clone();
        doc.services.insert(made);
        id
    });
    let s = |id: &Id| Target::service(id.clone());
    let own = Need { notes: Some("Its keys".into()), ..Need::new([s(&licence)]) };
    let guess = Need { suggested: Some(true), ..Need::new([s(&plain)]) };
    let mut web = Service::new("Web");
    web.needs = vec![Need::new([s(&licence)]), own, guess];
    web.data_on = vec![Target::device(nas.clone())];
    web.through_id = Some(proxy.clone());
    let web_id = web.id.clone();
    doc.services.insert(web);
    let mut sam = Person::new("Sam", PersonKind::Person);
    sam.needs = vec![Need::new([s(&licence)])];
    doc.people.insert(sam);
    doc.remove_services(&set(&[&licence, &proxy, &plain]));
    doc.remove_devices(&set(&[&nas]));
    let web = doc.services.get(web_id.as_str()).unwrap();
    let said: Vec<&str> = web.needs.iter().filter_map(|n| n.notes.as_deref()).collect();
    assert_eq!(said, ["Licence server (gone)", "Its keys: Licence server (gone)", "NAS (gone)"]);
    assert!(web.needs.iter().all(Need::is_gone) && web.data_on.is_empty() && web.through_id.is_none());
    assert!(doc.people.at(0).unwrap().needs[0].is_gone());
    // With another in its place the name goes, and one's own words stay.
    let mut needs = web.needs.clone();
    needs.iter_mut().for_each(Need::is_filled_again);
    assert_eq!(needs[0].notes, None);
    assert_eq!(needs[1].notes.as_deref(), Some("Its keys"));
}
