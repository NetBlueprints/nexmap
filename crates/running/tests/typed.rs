//! The typed list: what is said of a line is what is done with it, and a design that goes out as
//! a list comes back as it was.

#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, BTreeSet};

use nexmap_model::*;
use nexmap_running::typed::{Told, What, enter, enter_beside, write};

struct Dice(u64);

impl Dice {
    fn next(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n.max(1)
    }

    fn of<'a, T>(&mut self, all: &'a [T]) -> &'a T {
        &all[self.next(all.len())]
    }
}

const NAMES: [&str; 54] = [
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
    "The Internet",
    "UPS",
    "UPS cellar",
    "vlan 20",
    "needs you",
    "this or that",
    "2 of us",
    "at least one",
    "salt and pepper",
    "server",
    "device",
    "Postgres",
    "a  b",
    "note",
    "online",
    "service",
    "2nd of this name",
    "runs nowhere yet",
    "works better with x",
    "DHCP",
    "Pi-hole",
];

fn random(dice: &mut Dice, odd: bool, twins: bool) -> Document {
    let mut doc = Document::new("Text");
    let mut used = BTreeSet::new();
    let mut name = |dice: &mut Dice| loop {
        let own = match odd {
            true => (*dice.of(&NAMES)).to_owned(),
            false => format!("thing-{}", (b'a' + dice.next(26) as u8) as char),
        };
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
        DeviceType::MailServer,
    ];
    let layer = doc.layers.at(0).unwrap().id.clone();
    let mut devices: Vec<(Id, bool)> = Vec::new();
    for _ in 0..1 + dice.next(6) {
        let mut own = Device::new(dice.of(&kinds).clone(), 0., 0., layer.clone());
        own.name = name(dice);
        if !devices.is_empty() && dice.next(4) > 0 {
            let (far, is_ups) = dice.of(&devices).clone();
            if is_ups {
                doc.plugs.insert(Plug::new(own.id.clone(), Some(far)));
            } else {
                doc.links.insert(Link::new(far, own.id.clone(), layer.clone()));
            }
        }
        devices.push((own.id.clone(), own.device_type == DeviceType::Ups));
        doc.devices.insert(own);
    }
    let mut services: Vec<Id> = Vec::new();
    for _ in 0..dice.next(6) {
        let mut own = Service::new(name(dice));
        match dice.next(6) {
            0 => {}
            1 => own.runs_on = vec![Target::internet()],
            2 if !services.is_empty() => own.runs_on = vec![Target::service(dice.of(&services).clone())],
            _ => own.runs_on = vec![Target::device(dice.of(&devices).0.clone())],
        }
        if dice.next(3) == 0 {
            let notes = ["plain words", "one, two: three", "first\nsecond", "needs a look", "see #12"];
            own.notes = Some((*dice.of(&notes)).into());
        }
        services.push(own.id.clone());
        doc.services.insert(own);
    }
    for own in &services {
        for _ in 0..dice.next(3) {
            let mut any = Vec::new();
            for _ in 0..1 + dice.next(3) {
                let to = match dice.next(5) {
                    0 => Target::internet(),
                    1 => Target::device(dice.of(&devices).0.clone()),
                    _ => Target::service(dice.of(&services).clone()),
                };
                if to.service_id() != Some(own) && !any.contains(&to) {
                    any.push(to);
                }
            }
            if any.is_empty() {
                continue;
            }
            let mut need = Need::new(any);
            need.at_least = (need.any_of.len() > 2 && dice.next(2) == 0).then_some(2);
            need.optional = (dice.next(4) == 0).then_some(true);
            doc.services.update(own.as_str(), |s| s.needs.push(need));
        }
    }
    doc
}

/// All that matters here, in words, with the names for the ids.
fn facts(doc: &Document) -> BTreeMap<String, usize> {
    let tidy = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ").replace('"', "'");
    let device = |id: &Id| doc.devices.get(id.as_str()).map_or("gone".into(), |d| tidy(&d.name));
    let to = |t: &Target| match (t.device_id(), t.service_id()) {
        (Some(d), _) => format!("device {}", device(d)),
        (_, Some(s)) => {
            // Of two with one name it matters which.
            let on = |s: &Service| s.runs_on.first().and_then(|t| Some(device(t.device_id()?)));
            let own = doc.services.get(s.as_str());
            own.map_or("gone".into(), |s| format!("service {} on {:?}", tidy(&s.name), on(s)))
        }
        _ => "internet".into(),
    };
    let mut out = BTreeMap::new();
    let mut add = |t: String| *out.entry(t).or_insert(0) += 1;
    for d in doc.devices.iter() {
        add(format!("device {} is a {}", tidy(&d.name), d.device_type));
    }
    for l in doc.links.iter() {
        let mut ends = [device(&l.source_id), device(&l.target_id)];
        ends.sort();
        add(format!("link {ends:?}"));
    }
    for p in doc.plugs.iter() {
        add(format!("{} plugged into {:?}", device(&p.device_id), p.into_id.as_ref().map(device)));
    }
    for s in doc.services.iter() {
        let own = tidy(&s.name);
        add(format!("service {own}"));
        s.runs_on.iter().for_each(|on| add(format!("{own} on {}", to(on))));
        let needs: BTreeSet<String> = s
            .needs
            .iter()
            .map(|n| {
                let mut any: Vec<String> = n.any_of.iter().map(to).collect();
                any.sort();
                let least = n.at_least.unwrap_or(1);
                format!("{own} needs {least} of {any:?}, hard {}", !n.is_optional())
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
    let more = |a: &BTreeMap<String, usize>, b: &BTreeMap<String, usize>, word: &str| {
        let more = a.iter().filter(|(k, n)| b.get(*k).copied().unwrap_or(0) < **n);
        more.map(|(k, _)| format!("{word} {k}")).collect::<Vec<_>>()
    };
    [more(a, b, "LOST"), more(b, a, "NEW")].concat()
}

/// What went wrong on the way into an empty design, and into the design itself.
fn trip(doc: &Document) -> (Vec<String>, Vec<String>, String) {
    let text = write(doc);
    let before = facts(doc);
    let mut fresh = Document::new("Again");
    enter(&mut fresh, &text);
    let mut one = differ(&before, &facts(&fresh));
    if text.contains("not in this list") {
        one.retain(|t| t.starts_with("NEW"));
    }
    let mut same = doc.clone();
    enter(&mut same, &text);
    (one, differ(&before, &facts(&same)), text)
}

/// The same design with one thing less, for each thing in it.
fn smaller(doc: &Document) -> Vec<Document> {
    let mut out = Vec::new();
    let mut less = |change: &dyn Fn(&mut Document)| {
        let mut d = doc.clone();
        change(&mut d);
        out.push(d);
    };
    for s in doc.services.iter() {
        less(&|d| d.remove_services(&[s.id.clone()].into()));
        for n in 0..s.needs.len() {
            less(&|d| _ = d.services.update(s.id.as_str(), |s| drop(s.needs.remove(n))));
        }
        if s.notes.is_some() {
            less(&|d| _ = d.services.update(s.id.as_str(), |s| s.notes = None));
        }
    }
    for own in doc.devices.iter() {
        less(&|d| d.remove_devices(&[own.id.clone()].into()));
    }
    out
}

/// `ROUNDS` makes it look at more of them.
#[test]
fn any_design_goes_out_as_a_list_and_comes_back() {
    let rounds: usize = std::env::var("ROUNDS").ok().and_then(|r| r.parse().ok()).unwrap_or(200);
    let mut wrong: BTreeMap<String, String> = BTreeMap::new();
    let mut whole = 0;
    for (odd, twins) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut dice = Dice(77);
        for _ in 0..rounds {
            let doc = random(&mut dice, odd, twins);
            let (one, two, text) = trip(&doc);
            whole += usize::from(!text.contains("not in this list"));
            for (itself, bad) in [(false, one), (true, two)] {
                if bad.is_empty() || wrong.len() > 12 {
                    continue;
                }
                let of = |d: &Document| if itself { trip(d).1 } else { trip(d).0 };
                let mut doc = doc.clone();
                while let Some(d) = smaller(&doc).into_iter().find(|d| !of(d).is_empty()) {
                    doc = d;
                }
                let words = format!("{:#?}\n{}", of(&doc), trip(&doc).2);
                wrong.entry(format!("into itself: {itself}, {}", of(&doc)[0])).or_insert(words);
            }
        }
    }
    let words: Vec<String> = wrong.iter().map(|(k, v)| format!("{k}\n{v}")).collect();
    assert!(wrong.is_empty(), "{}", words.join("\n\n"));
    assert!(whole > rounds * 2, "most of them are whole: {whole} of {}", rounds * 4);
}

fn typed(text: &str) -> (Document, Vec<Told>) {
    let mut doc = Document::new("Typed");
    let told = enter(&mut doc, text);
    (doc, told)
}

fn device<'a>(doc: &'a Document, name: &str) -> &'a Device {
    doc.devices.iter().find(|d| d.name == name).unwrap_or_else(|| panic!("no device {name}"))
}

fn service<'a>(doc: &'a Document, name: &str) -> &'a Service {
    doc.services.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("no service {name}"))
}

/// What a service needs, by name.
fn needs(doc: &Document, name: &str) -> Vec<Vec<String>> {
    let to = |t: &Target| match (t.device_id(), t.service_id()) {
        (Some(d), _) => doc.devices.get(d.as_str()).unwrap().name.clone(),
        (_, Some(s)) => doc.services.get(s.as_str()).unwrap().name.clone(),
        _ => "internet".into(),
    };
    service(doc, name).needs.iter().map(|n| n.any_of.iter().map(to).collect()).collect()
}

#[test]
fn what_stands_under_a_ups_is_plugged_into_it() {
    let (doc, told) = typed("core: switch\n  den: server\nUPS office: 900 VA\n  core\n  box: server");
    let ups = &device(&doc, "UPS office").id;
    for name in ["core", "box"] {
        let own = &device(&doc, name).id;
        let plugs: Vec<_> = doc.plugs.iter().filter(|p| p.device_id == *own).collect();
        assert_eq!(plugs.len(), 1, "{name}");
        assert_eq!(plugs[0].into_id.as_ref(), Some(ups), "{name}");
    }
    assert!(!doc.links.iter().any(|l| l.source_id == *ups || l.target_id == *ups));
    assert_eq!(doc.links.len(), 1, "only the server on the switch");
    let last = told.iter().find(|t| t.name == "box").unwrap();
    assert!(last.said.iter().any(|w| w == "plugged into it"), "{:?}", last.said);
}

#[test]
fn a_mail_server_on_a_server_is_a_service_and_needs_what_it_says() {
    let text = "ESX: server\n  DNS\n  Mail gateway: mail server, needs DNS";
    let (doc, told) = typed(text);
    assert_eq!(doc.devices.len(), 1);
    assert_eq!(needs(&doc, "Mail gateway"), [["DNS"]]);
    assert!(service(&doc, "Mail gateway").notes.is_none());
    let line = told.iter().find(|t| t.name == "Mail gateway").unwrap();
    assert!(matches!(line.what, What::Service(_)));
    // Unless it is said to be one.
    let (doc, _) = typed("ESX: server\n  Mail gateway: mail server, device");
    assert_eq!(doc.devices.len(), 2);
}

#[test]
fn a_name_on_the_list_goes_before_a_word_with_a_meaning() {
    let (doc, _) = typed("DC01: server\n  DHCP\n  Phones: needs DHCP");
    assert_eq!(needs(&doc, "Phones"), [["DHCP"]]);
    assert!(service(&doc, "Phones").notes.is_none());
}

#[test]
fn a_need_typed_again_takes_the_place_of_the_old_one() {
    let (mut doc, _) = typed("DC01: server\n  DNS\n  Shop: needs DNS\nDC02: server");
    let was = service(&doc, "Shop").needs[0].id.clone();
    let mut beside = doc.clone();
    let text = "DC01\n  Shop: needs DNS or DC02";
    let told = enter(&mut doc, text);
    assert_eq!(needs(&doc, "Shop"), [["DNS", "DC02"]]);
    assert_eq!(service(&doc, "Shop").needs[0].id, was);
    assert_eq!(told[1].changed, [("DNS".to_owned(), "DNS or DC02".to_owned())]);

    let told = enter_beside(&mut beside, text, &[1].into());
    assert_eq!(needs(&beside, "Shop"), [vec!["DNS"], vec!["DNS", "DC02"]]);
    assert_eq!(told[1].changed.len(), 1, "what it would have replaced is still told");
}

#[test]
fn some_of_several_and_what_only_helps() {
    let (doc, told) =
        typed("a: server\nb: server\nc: server\nd: server\n  Shop: needs 2 of a, b, c, works better with d");
    let shop = service(&doc, "Shop");
    assert_eq!(needs(&doc, "Shop"), [vec!["a", "b", "c"], vec!["d"]]);
    assert_eq!((shop.needs[0].at_least, shop.needs[0].is_optional()), (Some(2), false));
    assert!(shop.needs[1].is_optional());
    let said = told.last().unwrap().said.join(" · ");
    assert!(said.contains("2 of") && said.contains("works better with"), "{said}");
    let list = write(&doc);
    assert!(list.contains("needs 2 of a or b or c"), "{list}");
    assert!(list.contains("works better with d"), "{list}");
}

#[test]
fn of_two_with_one_name_it_says_which() {
    let list = "a: server\n  Postgres\n  Shop: needs Postgres\nb: server\n  Postgres\n  Blog: needs Postgres\n  Wiki: needs Postgres on a";
    let (doc, told) = typed(list);
    assert_eq!(doc.services.iter().filter(|s| s.name == "Postgres").count(), 2);
    let on = |name: &str| {
        let to = service(&doc, name).needs[0].any_of[0].service_id().unwrap().clone();
        let on = doc.services.get(to.as_str()).unwrap().runs_on[0].device_id().unwrap().clone();
        doc.devices.get(on.as_str()).unwrap().name.clone()
    };
    assert_eq!((on("Shop"), on("Blog"), on("Wiki")), ("a".into(), "b".into(), "a".into()));
    let blog = told.iter().find(|t| t.name == "Blog").unwrap();
    assert_eq!(
        blog.kept,
        ["There are 2 called Postgres. This is the one on b. For another, write “Postgres on a”."]
    );
    assert!(told.iter().find(|t| t.name == "Wiki").unwrap().kept.is_empty());
}

#[test]
fn what_is_called_ups_or_internet_and_is_none_stays_what_it_is() {
    let (doc, _) = typed("UPS: server\n\"internet\": switch\n  box: server\n    Shop: needs \"internet\"");
    assert_eq!(device(&doc, "UPS").device_type, DeviceType::Server);
    assert_eq!(needs(&doc, "Shop"), [["internet"]]);
    assert_eq!(service(&doc, "Shop").needs[0].any_of[0].device_id(), Some(&device(&doc, "internet").id));
}
