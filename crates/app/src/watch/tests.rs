use nexmap_engine::{Code, Issue, analyze_health, rules, validate};
use nexmap_library::{Lost, Sight, Subject, Task, TaskState};
use nexmap_model::{Device, DeviceType, Document, Id, Link, Rack, Subnet};
use nexmap_rack::suggestions::Focus;

use super::look::{Index, Seen, Wish, meant, meant_in_racks};

fn device(document: &mut Document, name: &str, address: Option<&str>) -> Id {
    let mut device = Device::new(DeviceType::Switch, 0., 0., "l".into());
    device.name = name.into();
    device.management_ip = address.map(str::to_owned);
    let id = device.id.clone();
    document.devices.insert(device);
    id
}

fn task(id: usize, wish: Wish) -> Task {
    let watch = Some(wish.watch());
    Task {
        id: format!("t{id}").into(),
        project: "p".into(),
        title: wish.title,
        notes: String::new(),
        state: TaskState::ToDo,
        priority: Default::default(),
        due: None,
        object: wish.object,
        watch,
        created_at: 0,
        done_at: None,
    }
}

fn found(document: &Document, code: Code) -> Issue {
    let health = analyze_health(document).issues;
    validate(document).into_iter().chain(health).find(|i| i.code == code).expect("this is in the sample")
}

/// What is seen of one task about a finding, after the design is as it is.
fn sight(document: &Document, wish: &Wish) -> Option<Sight> {
    // Looked at once before, so that whatever is seen now is news.
    let (issues, health) = (validate(document), analyze_health(document));
    let broken = rules::evaluate(document);
    let racks = nexmap_rack::analyse(document, Focus::default());
    let seen = |racks| Seen { document, issues: [&issues, &health.issues], violations: &broken, racks };
    let mut one = task(0, wish.clone());
    one.watch.as_mut().unwrap().left = 9999;
    Index::new(vec![one]).look(&seen(Some(&racks))).pop().map(|(_, sight)| sight)
}

#[test]
fn a_shared_address_is_put_right_only_when_nobody_shares_it() {
    let mut design = Document::new("Office");
    let ids: Vec<Id> =
        ["SW-1", "SW-2", "SW-3"].iter().map(|n| device(&mut design, n, Some("192.0.2.1"))).collect();
    let wish = Wish::of(&design, &found(&design, Code::DuplicateIp));
    assert_eq!(
        (wish.title.as_str(), wish.says.as_str()),
        ("Give 3 devices different addresses", "192.0.2.1 is used in 3 places.")
    );
    let mut give = |id: &Id, address: &str| {
        design.devices.update(id.as_str(), |d| d.management_ip = Some(address.into()));
        sight(&design, &wish)
    };
    assert_eq!(give(&ids[0], "192.0.2.10"), Some(Sight::Left(1)));
    assert_eq!(give(&ids[1], "192.0.2.10"), Some(Sight::Left(0)), "another address, and another fault");
}

#[test]
fn six_without_links_count_down() {
    let mut design = Document::new("Office");
    let ids: Vec<Id> = (0..6).map(|n| device(&mut design, &format!("SW-{n}"), None)).collect();
    let wish = Wish::of_all(Code::DisconnectedDevice, 6);
    assert_eq!((wish.title.as_str(), wish.says.as_str()), ("Connect 6 devices", "Devices have no links."));
    assert_eq!(sight(&design, &wish), Some(Sight::Left(6)));
    design.links.insert(Link::new(ids[0].clone(), ids[1].clone(), "l".into()));
    assert_eq!(sight(&design, &wish), Some(Sight::Left(4)));
    for pair in ids[2..].chunks(2) {
        design.links.insert(Link::new(pair[0].clone(), pair[1].clone(), "l".into()));
    }
    assert_eq!(sight(&design, &wish), Some(Sight::Left(0)));
}

#[test]
fn a_deleted_device_is_a_question_and_the_last_device_says_nothing() {
    let mut design = Document::new("Office");
    let ids: Vec<Id> = (0..3).map(|n| device(&mut design, &format!("SW-{n}"), None)).collect();
    let wish = Wish::of(&design, &found(&design, Code::DisconnectedDevice));
    assert_eq!((wish.title.as_str(), wish.object.as_ref()), ("Connect SW-0", Some(&ids[0])));
    let mut without = design.clone();
    without.devices.remove(ids[0].as_str());
    assert_eq!(sight(&without, &wish), Some(Sight::Lost(Lost::Gone)));
    // With nothing left to join it to, nobody complains, and it still has no link.
    design.devices.retain(|d| d.id == ids[0]);
    assert!(validate(&design).is_empty());
    assert_eq!(sight(&design, &wish), None);
}

#[test]
fn a_list_that_was_cut_short_proves_nothing() {
    let mut design = Document::new("Office");
    let mut add = |cidr: String| design.subnets.insert(Subnet::new(cidr));
    add("10.200.0.0/16".into());
    add("10.200.1.0/24".into());
    let pair = Wish::of(&design, &found(&design, Code::OverlappingSubnet));
    for _ in 0..50 {
        design.subnets.insert(Subnet::new("10.0.0.0/8"));
    }
    assert!(validate(&design).iter().any(|i| i.code == Code::MoreFindings));
    // It may be among those that are not listed.
    assert!(matches!(sight(&design, &pair), None | Some(Sight::Left(1))));
}

#[test]
fn a_rule_that_is_off_is_not_kept() {
    let mut design = Document::new("Office");
    for n in 0..3 {
        device(&mut design, &format!("SW-{n}"), Some("192.0.2.1"));
    }
    let rule = rules::parse_rule(&design, "every switch connects to at least 1 router").expect("a rule");
    let id = rule.id.clone();
    design.custom_rules.insert(rule);
    let broken = rules::evaluate(&design).remove(0);
    let wish = Wish::of_rule(&design, &broken);
    assert_eq!((wish.title.as_str(), wish.left), ("Connect 3 devices to at least 1 “router”", 3));
    assert_eq!(sight(&design, &wish), Some(Sight::Left(3)));
    let mut off = design.clone();
    off.custom_rules.remove(id.as_str());
    assert_eq!(sight(&off, &wish), Some(Sight::Lost(Lost::RuleOff)));
    let layer = design.layers.at(0).unwrap().id.clone();
    let router = Device::new(DeviceType::Router, 0., 0., layer.clone());
    let switches: Vec<Id> = design.devices.ids().cloned().collect();
    for switch in switches {
        design.links.insert(Link::new(switch, router.id.clone(), layer.clone()));
    }
    design.devices.insert(router);
    assert_eq!(sight(&design, &wish), Some(Sight::Left(0)));
    // Nobody the rule is about is left, which is not the same as keeping it.
    let switches: Vec<Id> =
        design.devices.iter().filter(|d| d.device_type == DeviceType::Switch).map(|d| d.id.clone()).collect();
    for switch in switches {
        design.devices.update(switch.as_str(), |d| d.role = Some("Access".into()));
    }
    assert_eq!(sight(&design, &wish), Some(Sight::Lost(Lost::RuleOff)));
}

#[test]
fn what_the_racks_say_waits_until_they_were_looked_at() {
    let mut design = Document::new("Office");
    let rack = Rack { max_watts: Some(100.), ..Rack::new("Core", 24) };
    let at = rack.id.clone();
    design.racks.insert(rack);
    let server = device(&mut design, "APP-1", None);
    design.devices.update(server.as_str(), |d| {
        (d.rack_id, d.ru, d.watts, d.device_type) =
            (Some(at.clone()), Some(3), Some(600.), DeviceType::Server);
        d.power_feed = Some(nexmap_model::PowerFeed::A);
    });
    // Without a strip nobody could say what goes dark with a feed.
    let strip = device(&mut design, "PDU-A", None);
    design.devices.update(strip.as_str(), |d| {
        (d.rack_id, d.ru, d.device_type) = (Some(at.clone()), Some(1), DeviceType::Ups);
        d.look = Some("strip".into());
        d.interfaces = (1..=8).map(|n| nexmap_model::Interface::new(format!("C13-{n}"))).collect();
        d.power_feed = Some(nexmap_model::PowerFeed::A);
    });
    let racks = nexmap_rack::analyse(&design, Focus::default());
    let over = racks.suggestions.iter().find(|s| s.id.starts_with("power-cap")).unwrap();
    let wish = Wish::of_racks(&design, over);
    assert_eq!(
        (wish.title.as_str(), wish.subject.objects.as_slice()),
        ("Bring Core under its power cap", &[at.clone()][..])
    );
    let seen = Seen { document: &design, issues: [&[], &[]], violations: &[], racks: None };
    let mut one = task(0, wish.clone());
    one.watch.as_mut().unwrap().left = 9;
    assert!(Index::new(vec![one]).look(&seen).is_empty(), "the racks were not looked at");
    assert_eq!(sight(&design, &wish), Some(Sight::Left(1)));

    // A second supply, for one of the devices that have only one.
    let subject = meant_in_racks("Second power supply for APP-1", &server, &racks).expect("it has one feed");
    assert_eq!(meant_in_racks("Dust it", &server, &racks), None);
    let feed = Wish {
        title: "Second power supply".into(),
        object: Some(server.clone()),
        says: String::new(),
        subject,
        left: 1,
    };
    assert_eq!(sight(&design, &feed), Some(Sight::Left(1)));
    design.devices.update(server.as_str(), |d| d.power_feed = Some(nexmap_model::PowerFeed::Both));
    assert_eq!(sight(&design, &feed), Some(Sight::Left(0)));

    design.racks.update(at.as_str(), |r| r.max_watts = Some(5000.));
    assert_eq!(sight(&design, &wish), Some(Sight::Left(0)));
    design.racks.remove(at.as_str());
    assert_eq!(sight(&design, &wish), Some(Sight::Lost(Lost::Gone)));
}

#[test]
fn words_mean_a_finding_only_when_there_is_one_to_mean() {
    let mut design = Document::new("Office");
    let one = device(&mut design, "SW-1", Some("192.0.2.1"));
    let other = device(&mut design, "SW-2", Some("192.0.2.1"));
    let issues = validate(&design);
    let means = |words: &str, id: &Id| meant(words, id, issues.iter()).map(|i| i.code);
    assert_eq!(means("Give it its own address", &one), Some(Code::DuplicateIp));
    assert_eq!(means("Connect it to the core", &other), Some(Code::DisconnectedDevice));
    assert_eq!(means("Renew the licence", &one), None);
    assert_eq!(means("Find a new name", &one), None, "nothing is wrong with it");
}

#[test]
fn the_newest_open_task_is_the_one_a_finding_leads_to() {
    let mut design = Document::new("Office");
    device(&mut design, "SW-1", None);
    device(&mut design, "SW-2", None);
    let issue = found(&design, Code::DisconnectedDevice);
    let mut done = task(1, Wish::of(&design, &issue));
    (done.state, done.created_at) = (TaskState::Done, 9);
    let all = task(2, Wish::of_all(Code::DisconnectedDevice, 2));
    let index = Index::new(vec![done.clone(), all]);
    assert_eq!(index.for_issue(&issue).unwrap().id, "t2".into());
    let own = Wish::of(&design, &issue).subject;
    assert_eq!(index.same_as(&own).unwrap().id, "t1".into(), "the task for all is another");
    // From a later version, and so like any other task.
    let odd = Subject { kind: "weather".into(), code: "rain".into(), ..Subject::default() };
    let mut later =
        task(3, Wish { title: "x".into(), object: None, says: String::new(), subject: odd, left: 1 });
    later.watch.as_mut().unwrap().left = 4;
    let index = Index::new(vec![later]);
    assert!(!index.is_watching());
    assert_eq!(index.open().len(), 1);
}

/// Two thousand devices with a fault each, and ten thousand tasks.
#[test]
fn ten_thousand_tasks_and_two_thousand_devices_take_no_time() {
    let mut design = Document::new("Large");
    let ids: Vec<Id> = (0..2000)
        .map(|n| device(&mut design, &format!("SW-{n}"), Some(&format!("10.0.{}.{}", n / 250, n / 2 % 125))))
        .collect();
    assert_eq!(ids.len(), 2000);
    let issues = validate(&design);
    assert!(issues.len() > 2500, "{}", issues.len());
    let tasks: Vec<Task> =
        (0..10_000).map(|n| task(n, Wish::of(&design, &issues[n % issues.len()]))).collect();
    let time = std::time::Instant::now();
    let index = Index::new(tasks);
    let made = time.elapsed();
    let seen = Seen { document: &design, issues: [&issues, &[]], violations: &[], racks: None };
    let time = std::time::Instant::now();
    assert!(index.look(&seen).is_empty(), "all of them are as they were");
    let looked = time.elapsed();
    let time = std::time::Instant::now();
    assert!(issues.iter().take(40).all(|issue| index.for_issue(issue).is_some()));
    let rows = time.elapsed();
    eprintln!("index {made:?}, look {looked:?}, forty rows {rows:?}");
    // Far more than it takes, for a slow machine and a build that is not optimised.
    assert!(made.as_millis() < 2000 && looked.as_millis() < 2000 && rows.as_millis() < 100);
}

#[test]
fn each_line_of_what_helps_most_is_watched_by_what_it_promises() {
    use nexmap_advice::{Scope, look};
    let design = crate::helps::sample();
    let lines = look(&design, Scope::Everything, &|| false, &mut |_| {}).unwrap().lines;
    let mut titles = Vec::new();
    for line in &lines {
        let wish = Wish::of_help(line);
        assert_eq!(sight(&design, &wish), Some(Sight::Left(wish.left)), "{}", wish.title);
        let mut after = design.clone();
        line.change.apply(&mut after, Default::default());
        assert_eq!(sight(&after, &wish), Some(Sight::Left(0)), "{}", wish.title);
        // Two that fail alike are two tasks all the same.
        let index = Index::new(vec![task(0, wish.clone())]);
        let own = lines.iter().filter(|l| index.same_as(&Wish::of_help(l).subject).is_some());
        assert_eq!(own.count(), 1);
        titles.push(wish.title);
    }
    assert_eq!(
        titles,
        [
            "Add a second firewall beside FW-1",
            "Add a second link from ACC-2 to CORE-2",
            "Plug the second supply of File store into feed B",
        ]
    );
    // One that this version cannot read is a task like any other.
    let mut later = Wish::of_help(&lines[0]);
    later.subject.code = "earthquake".into();
    assert_eq!(sight(&design, &later), None);
}
