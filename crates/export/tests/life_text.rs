//! Whether anything of Lifelines is lost or changed on the way: through the typed list and
//! through a saved file, with odd names, and how long it takes when there is a lot.

#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, BTreeSet};

use nexmap_model::*;
use nexmap_running::typed::{enter, write};

struct Dice(u64);
impl Dice {
    fn next(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n.max(1)
    }
}

const NAMES: [&str; 44] = [
    "den",
    "Shop",
    "core",
    "Web shop",
    "Caddy",
    "Immich",
    "wifi",
    "dns",
    "gateway",
    "storage",
    "backup",
    "Shop, upstairs",
    "a: b",
    "a > b",
    "R&D (old)",
    "sync+share",
    "x / y",
    "2 nas",
    "10.0.0.5",
    "nas-1",
    "p3 nas",
    "AP unifi",
    "todo",
    "- list",
    "# mark",
    "\"quoted\"",
    "it's",
    "Öl",
    "متجر",
    "חנות",
    "商店",
    "🏠 house",
    "internet",
    "UPS",
    "vlan 20",
    "needs you",
    "this or that",
    "salt and pepper",
    "server",
    "Postgres",
    "a  b",
    "note",
    "online",
    "service",
];

/// Without what is known to go wrong, to see whether there is more.
fn calm() -> bool {
    std::env::var("CALM").is_ok()
}

fn random(dice: &mut Dice, odd: bool, twins: bool) -> Document {
    let mut doc = Document::new("Text");
    let mut used = BTreeSet::new();
    let mut name = |dice: &mut Dice| loop {
        let own = if odd {
            NAMES[dice.next(NAMES.len())].to_owned()
        } else {
            format!("thing-{}", (b'a' + dice.next(26) as u8) as char)
        };
        if calm() && ["UPS", "internet", "\"quoted\"", "a  b", "online"].contains(&own.as_str()) {
            continue;
        }
        if used.insert(own.to_lowercase()) || twins && dice.next(3) == 0 {
            return own;
        }
    };
    let kinds = [
        DeviceType::Router,
        DeviceType::Switch,
        DeviceType::Server,
        DeviceType::Nas,
        DeviceType::AccessPoint,
        DeviceType::Ups,
        DeviceType::Firewall,
        DeviceType::Generic,
    ];
    let mut devs: Vec<Id> = Vec::new();
    for _ in 0..1 + dice.next(5) {
        let layer = doc.layers.at(0).unwrap().id.clone();
        let mut own = Device::new(kinds[dice.next(kinds.len())].clone(), 0., 0., layer.clone());
        own.name = name(dice);
        if calm() && own.device_type == DeviceType::Ups {
            own.device_type = DeviceType::Server;
        }
        if !devs.is_empty() && dice.next(4) > 0 {
            let far = devs[dice.next(devs.len())].clone();
            doc.links.insert(Link::new(far, own.id.clone(), layer));
        }
        devs.push(own.id.clone());
        doc.devices.insert(own);
    }
    let mut svcs: Vec<Id> = Vec::new();
    for _ in 0..dice.next(6) {
        let mut own = Service::new(name(dice));
        match dice.next(6) {
            0 => {}
            1 => own.runs_on = vec![Target::internet()],
            2 if !svcs.is_empty() => own.runs_on = vec![Target::service(svcs[dice.next(svcs.len())].clone())],
            _ => own.runs_on = vec![Target::device(devs[dice.next(devs.len())].clone())],
        }
        if dice.next(3) == 0 {
            own.notes = Some(
                ["plain words", "one, two: three", "first\nsecond", "needs a look", "see #12"][dice.next(5)]
                    .into(),
            );
        }
        svcs.push(own.id.clone());
        doc.services.insert(own);
    }
    for at in 0..svcs.len() {
        for _ in 0..dice.next(3) {
            let mut any = Vec::new();
            for _ in 0..1 + dice.next(2) {
                let to = match dice.next(5) {
                    0 => Target::internet(),
                    1 => Target::device(devs[dice.next(devs.len())].clone()),
                    _ => Target::service(svcs[dice.next(svcs.len())].clone()),
                };
                if to.service_id() != Some(&svcs[at]) && !any.contains(&to) {
                    any.push(to);
                }
            }
            let known = |doc: &Document| {
                doc.services
                    .get(svcs[at].as_str())
                    .unwrap()
                    .needs
                    .iter()
                    .any(|n| n.any_of.iter().any(|t| any.contains(t)))
            };
            if !any.is_empty() && !(calm() && known(&doc)) {
                doc.services.update(svcs[at].as_str(), |s| s.needs.push(Need::new(any)));
            }
        }
    }
    doc
}

/// All that matters here, in words: with the names for the ids.
fn facts(doc: &Document) -> BTreeMap<String, usize> {
    let tidy = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ").replace('"', "'");
    let to = |t: &Target| {
        if let Some(d) = t.device_id() {
            return format!(
                "device {}",
                doc.devices.get(d.as_str()).map_or("gone".into(), |d| tidy(&d.name))
            );
        }
        if let Some(s) = t.service_id() {
            return format!(
                "service {}",
                doc.services.get(s.as_str()).map_or("gone".into(), |d| tidy(&d.name))
            );
        }
        "internet".into()
    };
    let mut out = BTreeMap::new();
    let mut add = |t: String| *out.entry(t).or_insert(0) += 1;
    for d in doc.devices.iter() {
        add(format!("device {} is a {}", tidy(&d.name), d.device_type));
    }
    for l in doc.links.iter() {
        let mut ends = [&l.source_id, &l.target_id]
            .map(|d| doc.devices.get(d.as_str()).map_or("gone".into(), |d| tidy(&d.name)));
        ends.sort();
        add(format!("link {ends:?}"));
    }
    for s in doc.services.iter() {
        let own = tidy(&s.name);
        add(format!("service {own}"));
        for on in &s.runs_on {
            add(format!("{own} on {}", to(on)));
        }
        let needs: BTreeSet<String> = s
            .needs
            .iter()
            .map(|n| {
                let mut any: Vec<String> = n.any_of.iter().map(to).collect();
                any.sort();
                format!("{own} needs {any:?}")
            })
            .collect();
        needs.into_iter().for_each(&mut add);
        if let Some(n) = &s.notes {
            add(format!("{own} note {:?}", n.lines().map(str::trim).collect::<Vec<_>>()));
        }
    }
    out
}

fn differ(a: &BTreeMap<String, usize>, b: &BTreeMap<String, usize>) -> Vec<String> {
    let mut out = Vec::new();
    for (k, n) in a {
        if b.get(k).copied().unwrap_or(0) < *n {
            out.push(format!("LOST {k}"))
        }
    }
    for (k, n) in b {
        if a.get(k).copied().unwrap_or(0) < *n {
            out.push(format!("NEW {k}"))
        }
    }
    out
}

/// What went wrong with this one: into an empty design, and into itself.
fn trip(doc: &Document) -> (Vec<String>, Vec<String>, String) {
    let text = write(doc);
    let told = text.contains("not in this list");
    let before = facts(doc);
    let mut fresh = Document::new("Again");
    enter(&mut fresh, &text);
    let mut one = differ(&before, &facts(&fresh));
    if told {
        one.retain(|t| t.starts_with("NEW"))
    }
    let mut same = doc.clone();
    enter(&mut same, &text);
    (one, differ(&before, &facts(&same)), text)
}

fn smaller(doc: &Document) -> Vec<Document> {
    let mut out = Vec::new();
    for s in doc.services.iter() {
        let mut d = doc.clone();
        d.remove_services(&[s.id.clone()].into());
        out.push(d);
        for n in 0..s.needs.len() {
            let mut d = doc.clone();
            d.services.update(s.id.as_str(), |s| drop(s.needs.remove(n)));
            out.push(d);
        }
        if s.notes.is_some() {
            let mut d = doc.clone();
            d.services.update(s.id.as_str(), |s| s.notes = None);
            out.push(d)
        }
    }
    for own in doc.devices.iter() {
        let mut d = doc.clone();
        d.remove_devices(&[own.id.clone()].into());
        out.push(d);
    }
    out
}

#[test]
#[ignore = "prints what the typed list loses or changes"]
fn text_out_and_in_again() {
    let rounds: usize = std::env::var("ROUNDS").ok().and_then(|r| r.parse().ok()).unwrap_or(2000);
    for (what, odd, twins) in
        [("plain names", false, false), ("odd names", true, false), ("twins", false, true)]
    {
        let mut dice = Dice(77);
        let (mut a, mut b) = (0, 0);
        let mut shown: BTreeMap<String, (Vec<String>, String)> = BTreeMap::new();
        for _ in 0..rounds {
            let mut doc = random(&mut dice, odd, twins);
            let (one, two, _) = trip(&doc);
            a += usize::from(!one.is_empty());
            b += usize::from(!two.is_empty());
            for which in 0..2 {
                let bad = |d: &Document| {
                    let t = trip(d);
                    if which == 0 { t.0 } else { t.1 }
                };
                if bad(&doc).is_empty() || shown.len() > 40 {
                    continue;
                }
                while let Some(d) = smaller(&doc).into_iter().find(|d| !bad(d).is_empty()) {
                    doc = d
                }
                let wrong = bad(&doc);
                shown.entry(format!("{which} {}", wrong[0])).or_insert((wrong, trip(&doc).2));
            }
        }
        println!("== {what}: {rounds} designs, {a} changed in an empty design, {b} changed in itself");
        for (k, (wrong, text)) in shown.iter().take(30) {
            println!("-- {} {wrong:?}\n{text}", if k.starts_with('0') { "EMPTY" } else { "ITSELF" });
        }
    }
}

/// Every id that something points at and that is not there.
fn dangling(doc: &Document) -> Vec<String> {
    let has = |t: &Target| {
        t.device_id().is_none_or(|d| doc.devices.contains(d.as_str()))
            && t.service_id().is_none_or(|s| doc.services.contains(s.as_str()))
    };
    let mut out = Vec::new();
    for s in doc.services.iter() {
        let all = s
            .runs_on
            .iter()
            .chain(&s.data_on)
            .chain(&s.backup_to)
            .chain(s.needs.iter().flat_map(|n| &n.any_of));
        if all.into_iter().any(|t| !has(t)) {
            out.push("target".to_owned())
        }
        if s.through_id.as_ref().is_some_and(|t| !doc.services.contains(t.as_str())) {
            out.push("through".to_owned())
        }
    }
    if doc.people.iter().any(|p| {
        p.needs.iter().flat_map(|n| &n.any_of).any(|t| !has(t))
            || p.devices.iter().any(|d| !doc.devices.contains(d.as_str()))
    }) {
        out.push("person".to_owned())
    }
    if doc.plugs.iter().any(|p| {
        !doc.devices.contains(p.device_id.as_str())
            || p.into_id.as_ref().is_some_and(|i| !doc.devices.contains(i.as_str()))
    }) {
        out.push("plug".to_owned())
    }
    out
}

/// Renames, moves, copies and deletes at random: nothing else may change, nothing may point
/// at what is gone, and a file gives back what went into it.
#[test]
fn changes_touch_nothing_else() {
    use nexmap_running::plan::move_to;
    let rounds: usize = std::env::var("ROUNDS").ok().and_then(|r| r.parse().ok()).unwrap_or(500);
    let mut dice = Dice(4242);
    let (mut lost_needs, mut through) = (0, 0);
    for _ in 0..rounds {
        let mut doc = random(&mut dice, true, true);
        let ids: Vec<Id> = doc.services.ids().cloned().collect();
        for id in &ids {
            if dice.next(4) == 0 && ids.len() > 1 {
                let far = ids[dice.next(ids.len())].clone();
                doc.services
                    .update(id.as_str(), |s| (s.reach, s.through_id) = (Some(Reach::Open), Some(far)));
            }
        }
        for _ in 0..12 {
            let before = doc.clone();
            let services: Vec<Id> = doc.services.ids().cloned().collect();
            let devices: Vec<Id> = doc.devices.ids().cloned().collect();
            if services.is_empty() || devices.is_empty() {
                break;
            }
            let one = services[dice.next(services.len())].clone();
            match dice.next(5) {
                0 => {
                    doc.services.update(one.as_str(), |s| s.name = NAMES[dice.next(NAMES.len())].into());
                    let same = |d: &Document| {
                        d.services
                            .iter()
                            .map(|s| (s.id.clone(), s.needs.clone(), s.runs_on.clone()))
                            .collect::<Vec<_>>()
                    };
                    assert_eq!(same(&before), same(&doc));
                }
                1 => {
                    let on = if dice.next(2) == 0 {
                        Target::device(devices[dice.next(devices.len())].clone())
                    } else {
                        Target::service(services[dice.next(services.len())].clone())
                    };
                    let done = move_to(&mut doc, &[one.clone()].into(), Some(&on), None);
                    assert_eq!(before.services.len(), doc.services.len());
                    for s in before.services.iter() {
                        let now = doc.services.get(s.id.as_str()).unwrap();
                        assert_eq!(
                            (&s.name, &s.needs, &s.notes, &s.through_id),
                            (&now.name, &now.needs, &now.notes, &now.through_id)
                        );
                        if s.id != one || done.is_err() {
                            assert_eq!(s.runs_on, now.runs_on)
                        }
                    }
                }
                2 => {
                    let made = nexmap_plan::running::duplicate(&mut doc, &[one.clone()].into());
                    assert_eq!(made.len(), 1);
                    for s in before.services.iter() {
                        assert_eq!(Some(s), doc.services.get(s.id.as_str()))
                    }
                    let (old, new) = (
                        before.services.get(one.as_str()).unwrap(),
                        doc.services.get(made[0].as_str()).unwrap(),
                    );
                    assert_eq!(
                        (old.needs.len(), &old.notes, old.runs_on.len()),
                        (new.needs.len(), &new.notes, new.runs_on.len())
                    );
                }
                n => {
                    if n == 3 {
                        doc.remove_services(&[one].into())
                    } else {
                        doc.remove_devices(&[devices[dice.next(devices.len())].clone()].into())
                    }
                    for now in doc.services.iter() {
                        let was = before.services.get(now.id.as_str()).unwrap();
                        assert_eq!((&was.name, &was.notes), (&now.name, &now.notes));
                        lost_needs += was.needs.len() - now.needs.len();
                    }
                }
            }
            let bad = dangling(&doc);
            through += bad.iter().filter(|b| *b == "through").count();
            assert!(bad.iter().all(|b| b == "through"), "{bad:?}");
        }
        let text = to_json(&doc).unwrap();
        let back = load(text.as_bytes()).unwrap();
        let mut first = facts(&doc);
        let again = facts(&back.document);
        first.retain(|k, n| again.get(k) != Some(n));
        assert!(first.is_empty(), "{first:?} {:?}", back.summary());
    }
    println!(
        "{rounds} designs with 12 changes each: {lost_needs} needs gone without a word on deleting, {through} times open through something that is gone"
    );
}

#[test]
#[ignore = "prints how long it takes"]
fn how_long_it_takes() {
    use nexmap_export::onesheet::{read::Facts, stops::Stops};
    use nexmap_running::{
        cut::Ways,
        net::Net,
        plan::{Ask, Design, Key},
    };
    use std::time::Instant;
    for (machines, services) in [(50, 50), (500, 500), (1000, 5000), (5000, 5000)] {
        let doc = nexmap_running::examples::large(machines, services);
        println!(
            "== {} devices, {} services, {} links",
            doc.devices.len(),
            doc.services.len(),
            doc.links.len()
        );
        let timed = |what: &str, run: &mut dyn FnMut()| {
            let t = Instant::now();
            run();
            println!("   {what}: {:.0?}", t.elapsed())
        };
        timed("net", &mut || drop(Net::new(&doc)));
        let net = Net::new(&doc);
        timed("ways", &mut || drop(Ways::new(&doc, &net)));
        timed("plan", &mut || drop(Design::new(&doc)));
        timed("facts", &mut || drop(Facts::read(&doc)));
        let design = Design::new(&doc);
        let facts = Facts::read(&doc);
        timed("ask mains", &mut || drop(Ask::whole(&design, &[Key::Mains])));
        let switch = Key::Device(doc.devices.iter().find(|d| d.name == "Switch 1").unwrap().id.clone());
        timed("ask switch", &mut || drop(Ask::whole(&design, std::slice::from_ref(&switch))));
        timed("sheet switch", &mut || drop(Stops::new(&facts, std::slice::from_ref(&switch))));
        timed("weights", &mut || drop(nexmap_running::plan::Weights::new(&design, &Default::default())));
        timed("typed out", &mut || drop(write(&doc)));
        let text = write(&doc);
        timed("typed in", &mut || drop(enter(&mut Document::new("x"), &text)));
        timed("typed into itself", &mut || drop(enter(&mut doc.clone(), &text)));
        timed("json", &mut || drop(load(to_json(&doc).unwrap().as_bytes())));
    }
    // Long names, one long chain and one large circle.
    let mut doc = nexmap_running::examples::bare();
    let layer = doc.layers.at(0).unwrap().id.clone();
    let mut host = Device::new(DeviceType::Server, 0., 0., layer);
    host.name = "h".repeat(20_000);
    let on = host.id.clone();
    doc.devices.insert(host);
    let ids: Vec<Id> = (0..5000).map(|n| Id::from(format!("s{n}").as_str())).collect();
    for (n, id) in ids.iter().enumerate() {
        let mut s = Service::new(if n % 500 == 0 { String::new() } else { format!("s{n}") });
        s.id = id.clone();
        s.runs_on = vec![Target::device(on.clone())];
        s.needs = vec![Need::new([Target::service(ids[(n + 1) % ids.len()].clone())])];
        doc.services.insert(s);
    }
    let t = Instant::now();
    let design = Design::new(&doc);
    let ask = Ask::whole(&design, &[Key::Device(on.clone())]).unwrap();
    println!(
        "circle of 5000: {} in {:.0?}",
        ask.sentence(&design).chars().take(80).collect::<String>(),
        t.elapsed()
    );
    let t = Instant::now();
    let back = ask.back(&design).len();
    println!("   start order {back} in {:.0?}", t.elapsed());
    doc.services.update("s4999", |s| s.needs.clear());
    let design = Design::new(&doc);
    let t = Instant::now();
    let ask = Ask::whole(&design, &[Key::Service("s4999".into())]).unwrap();
    println!("chain of 5000: {} in {:.0?}", ask.sentence(&design), t.elapsed());
    // Each on the next one.
    for (n, id) in ids.iter().enumerate().skip(1) {
        doc.services.update(id.as_str(), |s| {
            (s.needs, s.runs_on) = (vec![], vec![Target::service(ids[n - 1].clone())])
        });
    }
    let t = Instant::now();
    let design = Design::new(&doc);
    let ask = Ask::whole(&design, &[Key::Device(on)]).unwrap();
    println!(
        "5000 inside each other: {} in {:.0?}",
        ask.sentence(&design).chars().take(60).collect::<String>(),
        t.elapsed()
    );
    let t = Instant::now();
    println!("   typed out {} characters in {:.0?}", write(&doc).len(), t.elapsed());
}

/// Numbers that no form gives but a file may.
#[test]
fn odd_numbers_do_no_harm() {
    use nexmap_export::onesheet::{read::Facts, stops::Stops};
    use nexmap_running::{
        cut::Ways,
        net::Net,
        plan::{Ask, Design, Key},
        tale::{self, Mishap, Tale},
    };
    let odd = [-1., 0., 1e-300, 0.5, 1e18, 1e308, f64::MAX, f64::NAN, f64::INFINITY];
    for watts in odd {
        for wh in odd {
            let mut doc = Document::new("Odd");
            enter(
                &mut doc,
                "Internet > core\ncore: switch\n  a: server\n    Shop: service, needs internet\nUPS\n  a\n  core",
            );
            let ids: Vec<Id> = doc.devices.ids().cloned().collect();
            for id in ids {
                doc.devices.update(id.as_str(), |d| (d.watts, d.battery_wh) = (Some(watts), Some(wh)));
            }
            let (design, facts, net) = (Design::new(&doc), Facts::read(&doc), Net::new(&doc));
            let ask = Ask::whole(&design, &[Key::Mains]).unwrap();
            let _ = (ask.sentence(&design), ask.back(&design));
            if let Some(s) = Stops::new(&facts, &[Key::Mains]) {
                let _ = s.words(&facts);
            }
            let calm = Tale::calm(&net);
            let tale = Tale::happen(&net, Mishap::Outage, 0., &calm).and_cut(&net, &Ways::new(&doc, &net));
            let _ = tale::words(&net, &tale, 60.);
            let _ = nexmap_export::viewer::html(&doc, &Default::default());
        }
    }
}

/// Files of an earlier version: `DIR` holds what [`write_files`] wrote there.
#[test]
#[ignore = "needs files from another version"]
fn files_of_another_version() {
    let dir = std::env::var("DIR").unwrap();
    for (name, make) in nexmap_running::sizes::ALL.iter() {
        let read = std::fs::read(format!("{dir}/{name}.json")).unwrap();
        let back = load(&read).unwrap();
        println!(
            "{name}: summary {:?}, differs {:?}",
            back.summary(),
            differ(&facts(&make()), &facts(&back.document)).len()
        );
    }
}

#[test]
#[ignore = "writes files for another version"]
fn write_files() {
    let dir = std::env::var("DIR").unwrap();
    for (name, make) in nexmap_running::sizes::ALL.iter() {
        std::fs::write(format!("{dir}/{name}.json"), to_json(&make()).unwrap()).unwrap();
    }
    let page = nexmap_export::viewer::html(&nexmap_running::examples::office(), &Default::default());
    std::fs::write(format!("{dir}/office.html"), page.bytes).unwrap();
}
