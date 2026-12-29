#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;

use nexmap_engine::{LengthUnit, health::is_outside, topology::display_name};
use nexmap_model::*;
use nexmap_plan::{
    blast::{StressTest, Target},
    templates::{TEMPLATES, build},
};
use nexmap_rack::{Focus, analyse, power::DarkReason, rooms};
use nexmap_running::{examples, sizes};

use super::*;
use crate::sums::is_theirs;

fn ask(document: &Document) -> Advice {
    look(document, Scope::Everything, &|| false, &mut |_| {}).unwrap()
}

fn layer(document: &Document) -> Id {
    document.layers.at(0).unwrap().id.clone()
}

fn add(document: &mut Document, kind: DeviceType, name: &str) -> Id {
    let device = Device { id: name.into(), name: name.into(), ..Device::new(kind, 0., 0., layer(document)) };
    document.devices.insert(device);
    name.into()
}

fn join(document: &mut Document, a: &str, b: &str) {
    let link = Link::new(a.into(), b.into(), layer(document));
    document.links.insert(Link { id: format!("{a}~{b}~{}", document.links.len()).into(), ..link });
}

/// From "type:name" words and "a>b" links.
fn design(devices: &str, links: &str) -> Document {
    let mut document = Document::new("Test");
    for word in devices.split_whitespace() {
        let (kind, name) = word.split_once(':').unwrap();
        add(&mut document, kind.into(), name);
    }
    for word in links.split_whitespace() {
        let (a, b) = word.split_once('>').unwrap();
        join(&mut document, a, b);
    }
    document
}

fn supply(name: &str) -> (DevicePart, Interface) {
    let part = DevicePart { id: name.into(), name: Some(name.into()), ..DevicePart::new(PartKind::Supply) };
    let inlet =
        Interface { kind: Some("C14 inlet".into()), part_id: Some(name.into()), ..Interface::new(name) };
    (part, inlet)
}

/// A unit in rack "r1" with this many supplies, all on feed A unless it says otherwise.
fn unit(document: &mut Document, name: &str, ru: i32, supplies: usize) {
    let id = add(document, DeviceType::Server, name);
    document.devices.update(id.as_str(), |d| {
        (d.rack_id, d.ru, d.ru_span, d.watts) = (Some("r1".into()), Some(ru), Some(1), Some(200.));
        for n in 1..=supplies {
            let (part, inlet) = supply(&format!("{name}-psu{n}"));
            d.parts.push(part);
            d.interfaces.push(inlet);
        }
    });
}

fn strip(document: &mut Document, name: &str, feed: PowerFeed, outlets: usize) {
    let id = add(document, DeviceType::Ups, name);
    document.devices.update(id.as_str(), |d| {
        (d.rack_id, d.ru, d.ru_span) = (Some("r1".into()), Some(1), Some(20));
        (d.mount, d.side) = (Some(Mount::Rail), Some(Face::Rear));
        d.bay = Some(if feed == PowerFeed::A { Bay::Right } else { Bay::Left });
        d.power_feed = Some(feed);
        d.interfaces = (1..=outlets).map(|i| Interface::new(format!("C13-{i}"))).collect();
    });
}

fn racked() -> Document {
    let mut document = Document::new("Rack");
    document.racks.insert(Rack { id: "r1".into(), ..Rack::new("Rack 1", 24) });
    document
}

// ---- what the tests of the app say ----------------------------------------

/// What each feed costs, as "If a feed fails" and then a stress test of what is dark say it.
fn feeds(document: &Document, stress: &StressTest) -> [(HashSet<Id>, HashSet<Id>); 2] {
    analyse(document, Focus::default()).failures.map(|failure| {
        // What has no power today cuts off the same as what goes dark.
        let off: HashSet<Id> = failure.dark.keys().cloned().collect();
        let dark = failure.dark.into_iter().filter(|(_, why)| *why != DarkReason::Unpowered);
        let cut = match off.is_empty() {
            true => HashSet::new(),
            false => stress.fail(&off, &Target::AnyExit).isolated,
        };
        (dark.map(|(id, _)| id).collect(), cut)
    })
}

/// Everything that can fail in a design, one at a time.
fn troubles(document: &Document) -> Vec<Trouble> {
    let mut all: Vec<Trouble> = document.devices.ids().cloned().map(Trouble::Device).collect();
    let mut channels = BTreeSet::new();
    for link in document.links.iter().filter(|l| l.source_id != l.target_id) {
        let ends = (
            link.source_id.clone().min(link.target_id.clone()),
            link.source_id.clone().max(link.target_id.clone()),
        );
        match &link.lacp {
            Some(name) if channels.insert((ends, name.clone())) => {
                let same = |l: &&Link| {
                    l.lacp.as_ref() == Some(name) && l.touches(&link.source_id) && l.touches(&link.target_id)
                };
                all.push(Trouble::Links(document.links.iter().filter(same).map(|l| l.id.clone()).collect()));
            }
            Some(_) => {}
            None => all.push(Trouble::Links(vec![link.id.clone()])),
        }
    }
    all
}

fn lost(document: &Document, stress: &StressTest, trouble: &Trouble) -> HashSet<Id> {
    match trouble {
        Trouble::Device(id) => stress.fail([id], &Target::AnyExit).isolated,
        Trouble::Links(ids) => stress.cut(&ids.iter().cloned().collect(), &Target::AnyExit).isolated,
        Trouble::Feed(feed) => {
            let (dark, cut) = feeds(document, stress)[*feed as usize].clone();
            dark.into_iter().chain(cut).collect()
        }
    }
}

/// What is said of all the devices or links at once is what Health finds, and what it still
/// finds is named.
fn holds_what_is_said_without_a_line(document: &Document, advice: &Advice, what: &str) {
    let said = advice.notes.join(" ");
    let what = format!("{what}: {said}");
    let health = nexmap_engine::analyze_health(document);
    let links = || health.critical_links.iter().map(|id| document.links.get(id.as_str()).unwrap());
    let name = |id: &Id| display_name(document.devices.get(id.as_str()).unwrap()).to_owned();
    let named = || {
        links().any(|l| {
            let (a, b) = (name(&l.source_id), name(&l.target_id));
            let between = |a: &str, b: &str| said.contains(&format!("between {a} and {b} has no backup"));
            between(&a, &b) || between(&b, &a)
        })
    };
    if said.contains("Whatever single device") {
        assert!(advice.lines.is_empty() && health.single_points.is_empty(), "{what}");
        let stress = StressTest::new(document);
        for id in document.devices.ids() {
            assert!(stress.fail([id], &Target::AnyExit).isolated.is_empty(), "{what} But {id:?}");
        }
        assert_eq!(said.contains("Whatever single device or link fails"), links().next().is_none(), "{what}");
        assert_eq!(named(), links().next().is_some(), "{what}");
    }
    if said.contains("has no backup, though") {
        assert!(named(), "{what}");
    }
    let kind = |id: &Id| document.devices.get(id.as_str()).unwrap().device_type.clone();
    let ours = |l: &&Link| !is_theirs(&kind(&l.source_id)) || !is_theirs(&kind(&l.target_id));
    if said.contains("there once, and a second provider") {
        assert_eq!(named(), links().any(|l| ours(&l)), "{what}");
    }
    assert!(!said.contains("stay connected") || said.contains("Whatever single device"), "{what}");
}

/// Holds an answer against the tests of the app, one failure at a time. Returns how many lines
/// it had.
fn hold(document: &Document, what: &str) -> usize {
    let mut early = Vec::new();
    let before = document.clone();
    let advice = look(document, Scope::Everything, &|| false, &mut |a| early.push(a)).unwrap();
    assert_eq!(*document, before, "{what}: the design is left alone");
    assert_eq!(advice, ask(document), "{what}: the same answer twice");
    assert!(advice.lines.len() <= MOST);
    assert!(!advice.lines.is_empty() || !advice.notes.is_empty(), "{what}: never without a word");
    holds_what_is_said_without_a_line(document, &advice, what);
    // And nowhere where the list says that a second one would keep nothing.
    for note in advice.notes.iter().filter(|n| n.contains("one cable by nature")) {
        let hang = note.split(" still hang").nth(1).and_then(|n| n.split(" on ").nth(1)).unwrap();
        let weak = document.devices.iter().filter(|d| hang.starts_with(&format!("{}. ", d.name)));
        for device in weak {
            assert!(!Twins::new(document).help(&device.id), "{what}: {note}");
        }
    }
    let weigh = |ids: &HashSet<Id>| -> usize {
        ids.iter().filter_map(|id| document.devices.get(id.as_str())).map(|d| weight(&d.device_type)).sum()
    };
    let stress = StressTest::new(document);
    let (all, power) = (troubles(document), feeds(document, &stress));
    let costs: Vec<HashSet<Id>> = all.iter().map(|t| lost(document, &stress, t)).collect();
    let drawn = nexmap_engine::health::exits(&document.devices.iter().collect::<Vec<_>>(), &{
        let graph = nexmap_engine::graph::Graph::new(document);
        (0..document.devices.len()).map(|i| graph.edges(i).to_vec()).collect::<Vec<_>>()
    });
    let none = without_power(document);
    let clear = none.is_empty()
        && all.iter().zip(&costs).all(|(t, lost)| match t {
            Trouble::Device(id) => {
                lost.is_empty() || is_outside(&document.devices.get(id.as_str()).unwrap().device_type)
            }
            _ => lost.is_empty(),
        })
        && power.iter().all(|(dark, _)| dark.is_empty());
    assert!(!clear || advice.lines.is_empty(), "{what}: nothing to say about a design without a fault");
    // Gear that has no power today is no worse off for some that can fail.
    for line in advice.lines.iter().chain(early.iter().flat_map(|a| &a.lines)) {
        let what = format!("{what}: {} {}", line.title, line.says);
        let mut after = document.clone();
        line.change.apply(&mut after, LengthUnit::Metres);
        let then = StressTest::new(&after);
        // What is promised is what the tests say, before and after.
        let (now, left) = (lost(document, &stress, &line.trouble), lost(&after, &then, &line.trouble));
        assert_eq!((now.len(), left.len()), (line.before, line.after), "{what}");
        // The buttons that add a backup go by this, and offer it wherever the list does.
        if let Change::Twin(twin) = &line.change {
            assert!(Twins::new(document).help(&twin.device), "{what}");
        }
        let wakes = !line.wakes.is_empty();
        if wakes {
            // It has no power today, whatever fails, and is on with this, also when that feed fails.
            let then = feeds(&after, &then);
            let Trouble::Feed(feed) = line.trouble else { panic!("{what}") };
            assert_eq!(line.wakes, line.saved, "{what}");
            for id in &line.wakes {
                assert!(none.contains(id) && !without_power(&after).contains(id), "{what}");
                assert!(!then[feed as usize].0.contains(id), "{what}");
            }
            assert!(line.says.contains(" no power. With this, "), "{what}");
        }
        assert!(
            !line.saved.is_empty()
                && line
                    .saved
                    .iter()
                    .all(|id| wakes || now.contains(id) && (!left.contains(id) || line.still.contains(id))),
            "{what}"
        );
        // What stays on is what the test of the feed says, and so is who still has no way out.
        if let Trouble::Feed(feed) = line.trouble {
            let (dark, _) = &power[feed as usize];
            let (then_dark, then_cut) = &feeds(&after, &then)[feed as usize];
            let on: HashSet<Id> = dark.difference(then_dark).cloned().collect();
            let still: HashSet<Id> = on.intersection(then_cut).cloned().collect();
            assert!(wakes || !on.is_empty(), "{what}");
            assert_eq!(line.dark.iter().cloned().collect::<HashSet<_>>(), on, "{what}");
            assert_eq!(line.still.iter().cloned().collect::<HashSet<_>>(), still, "{what}");
            assert_eq!(line.says.contains(" still "), !wakes && !still.is_empty(), "{what}");
            assert!(wakes || still.is_empty() || !line.says.contains("keep going"), "{what}");
        } else {
            assert!(line.dark.is_empty() && line.still.is_empty(), "{what}");
        }
        // A task that watches it is open today and done with this, and with the reverse undone.
        let promise = line.promise();
        let left = |document: &Document| Today::new(document).left(&promise);
        assert_eq!(left(document), Some(promise.keeps.len()), "{what}: {promise:?}");
        assert_eq!(left(&after), Some(0), "{what}: {promise:?}");
        assert!(
            line.says.starts_with(&format!("Today {}", line.today)) || line.today.starts_with("once "),
            "{what}"
        );
        // Nothing else costs more than it did.
        let mut gain = 0;
        for (trouble, cost) in all.iter().zip(&costs) {
            let mut left = lost(&after, &then, trouble);
            left.retain(|id| document.devices.contains(id.as_str()));
            assert!(weigh(&left) <= weigh(cost) && left.len() <= cost.len(), "{what}: worse if {trouble:?}");
            gain += weigh(cost) - weigh(&left);
        }
        let mut gain_in_power = 0;
        for ((dark, cut), (left, left_cut)) in power.iter().zip(feeds(&after, &then)) {
            let all: HashSet<Id> = dark.union(cut).cloned().collect();
            assert!(
                left.union(&left_cut).all(|id| all.contains(id)
                    || none.contains(id)
                    || !document.devices.contains(id.as_str())),
                "{what}"
            );
            assert!(
                left.iter().all(|id| dark.contains(id)
                    || none.contains(id)
                    || !document.devices.contains(id.as_str())),
                "{what}: nothing new goes dark"
            );
            gain_in_power += (weigh(dark) + weigh(cut)).saturating_sub(weigh(&left) + weigh(&left_cut));
        }
        // And the order goes by what is saved over all of them.
        match &line.change {
            Change::Link { from, .. }
                if document.devices.get(from.as_str()).unwrap().device_type == DeviceType::Switch =>
            {
                assert!(drawn.is_empty() || line.worth == gain, "{what}: {} and {gain}", line.worth);
            }
            Change::Link { .. } => {
                assert!(drawn.is_empty() || line.worth <= gain, "{what}: {} and {gain}", line.worth)
            }
            Change::Twin(_) => {
                assert!(drawn.is_empty() || line.worth == gain, "{what}: {} and {gain}", line.worth)
            }
            _ => assert_eq!(line.worth, gain_in_power, "{what}"),
        }
    }
    advice.lines.len()
}

struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n.max(1)
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }
}

/// Any network that somebody could draw, sensible or not, with a rack beside it.
fn random(dice: &mut Dice, case: usize) -> Document {
    use DeviceType::*;
    let kinds = [
        Switch,
        Switch,
        Switch,
        Router,
        Firewall,
        Server,
        Server,
        Nas,
        EndUser,
        Printer,
        AccessPoint,
        Isp,
        Modem,
        Cloud,
    ];
    let mut document = if case.is_multiple_of(3) { racked() } else { Document::new("Random") };
    let n = 3 + dice.below(24);
    for i in 0..n {
        // Some designs draw no way out.
        let kind = if case.is_multiple_of(5) {
            [Switch, Server, EndUser][dice.below(3)].clone()
        } else {
            kinds[dice.below(kinds.len())].clone()
        };
        let id = add(&mut document, kind, &format!("d{i:02}"));
        let ports = dice.below(5);
        document.devices.update(id.as_str(), |d| {
            d.interfaces = (0..ports)
                .map(|p| Interface { speed: Some("1G".into()), ..Interface::new(format!("Gi{p}")) })
                .collect();
        });
    }
    for i in 0..n + dice.below(n) {
        // Mostly a tree, so that things hang on each other.
        let a = if i < n { i } else { dice.below(n) };
        let b = if i < n && !dice.one_in(9) { dice.below(i.max(1)) } else { dice.below(n) };
        join(&mut document, &format!("d{a:02}"), &format!("d{b:02}"));
        let id = document.links.ids().last().cloned().unwrap();
        let channel = dice.one_in(6).then(|| "Po1".to_owned());
        document.links.update(id.as_str(), |l| l.lacp = channel);
        if dice.one_in(8) {
            join(&mut document, &format!("d{a:02}"), &format!("d{b:02}"));
        }
    }
    if case.is_multiple_of(3) {
        if !dice.one_in(4) {
            strip(&mut document, "PDU-A", PowerFeed::A, 1 + dice.below(8));
        }
        if dice.one_in(2) {
            strip(&mut document, "PDU-B", PowerFeed::B, 1 + dice.below(8));
        }
        for i in 0..n.min(2 + dice.below(8)) {
            let supplies = dice.below(4);
            let feed =
                [None, Some(PowerFeed::A), Some(PowerFeed::B), Some(PowerFeed::Both)][dice.below(4)].clone();
            let bay = dice.one_in(3);
            document.devices.update(&format!("d{i:02}"), |d| {
                (d.rack_id, d.ru, d.ru_span, d.watts) =
                    (Some("r1".into()), Some(i as i32 + 1), Some(1), Some(150.));
                d.power_feed = feed;
                for n in 1..=supplies {
                    let (part, inlet) = supply(&format!("d{i:02}-psu{n}"));
                    d.parts.push(part);
                    d.interfaces.push(inlet);
                }
                if bay {
                    d.parts.push(DevicePart { empty: Some(true), ..DevicePart::new(PartKind::Supply) });
                }
            });
        }
        // Some of the cords are recorded.
        let ends: Vec<PortRef> = document
            .devices
            .iter()
            .filter(|d| d.id.as_str().starts_with('d'))
            .flat_map(|d| {
                d.interfaces
                    .iter()
                    .filter(|p| p.part_id.is_some())
                    .map(|p| PortRef { device_id: d.id.clone(), iface_id: p.id.clone() })
            })
            .collect();
        for (i, end) in ends.into_iter().enumerate().filter(|(i, _)| i % 3 == 0) {
            let at = ["PDU-A", "PDU-B"][dice.below(2)];
            let outlet = document.devices.get(at).and_then(|d| d.interfaces.get(i / 3)).map(|p| p.id.clone());
            if let Some(iface_id) = outlet {
                document.rack_cables.insert(RackCable::new(
                    end,
                    PortRef { device_id: at.into(), iface_id },
                    "#000",
                ));
            }
        }
    }
    document
}

#[test]
fn what_is_promised_holds_in_every_ready_made_design() {
    let mut lines = 0;
    for template in TEMPLATES {
        lines += hold(&build(template.key).unwrap(), template.key);
    }
    for room in rooms::ready() {
        lines += hold(&room.document(LengthUnit::Metres), room.key());
        if let Some(document) = room.on_both_sides(LengthUnit::Metres) {
            lines += hold(&document, room.key());
        }
    }
    assert!(lines > 20, "{lines}");
}

/// Each line done one after the other, until there is none, holds all the way.
#[test]
fn what_is_said_at_the_end_of_the_list_is_what_health_finds() {
    let mut ends = Vec::new();
    let both = rooms::ready().filter_map(|r| Some((r.key(), r.on_both_sides(LengthUnit::Metres)?)));
    let drawn = TEMPLATES.iter().map(|t| (t.key, build(t.key).unwrap()));
    for (key, mut document) in both.chain(drawn) {
        for step in 0.. {
            hold(&document, &format!("{key}, step {step}"));
            let advice = ask(&document);
            let Some(line) = advice.lines.first() else {
                ends.push((key, advice.notes.join(" ")));
                break;
            };
            assert!(step < 60, "{key} comes to an end");
            line.change.apply(&mut document, LengthUnit::Metres);
        }
    }
    let end = |key: &str| ends.iter().find(|(k, _)| *k == key).map(|(_, said)| said.as_str()).unwrap();
    let sound =
        "Nothing would make this safer. Whatever single device or link fails, the others keep their way out.";
    assert_eq!(end("server-room"), sound);
    assert_eq!(
        end("site-shop"),
        "Nothing more stands out. Whatever single device fails, the others keep their way out. The link between fw-01 and backup-line has no backup, though: if it fails, backup-line is cut off from the rest."
    );
}

/// The router has one cable, to the firewall. It is a way out of its own, so losing the firewall
/// does not cut it off by the count of single points, and it is still parted from the rest.
#[test]
fn a_link_without_a_backup_is_named_where_no_device_is_left() {
    let ring = "SW-1>FW-1 SW-1>FW-2 SW-2>FW-1 SW-2>FW-2 SW-1>SW-2 S1>SW-1 S1>SW-2";
    let mut document = design(
        "router:R1 firewall:FW-1 firewall:FW-2 switch:SW-1 switch:SW-2 server:S1",
        &format!("R1>FW-1 {ring}"),
    );
    let said = ask(&document);
    assert!(said.lines.is_empty());
    assert_eq!(
        said.notes[0],
        "Nothing more stands out. Whatever single device fails, the others keep their way out. The link between FW-1 and R1 has no backup, though: if it fails, R1 is cut off from the rest."
    );
    join(&mut document, "R1", "FW-2");
    assert_eq!(
        ask(&document).notes[0],
        "Nothing would make this safer. Whatever single device or link fails, the others keep their way out."
    );
}

#[test]
fn what_is_promised_holds_in_random_designs() {
    let mut seen = [0; 5];
    let mut lines = 0;
    // All but the first found designs without a way out in which a second device made things worse,
    // the last two when the link to one device by itself was cut.
    let own = std::env::var("NEXMAP_SEED").ok().and_then(|seed| seed.parse().ok());
    let runs =
        own.map_or(vec![(20, 1000), (77, 200), (1234, 1000), (2, 600), (17, 250)], |seed| vec![(seed, 1500)]);
    for (seed, cases) in runs {
        let mut dice = Dice(seed);
        for case in 0..cases {
            let document = random(&mut dice, case);
            lines += hold(&document, &format!("seed {seed}, case {case}"));
            for line in ask(&document).lines {
                seen[match line.change {
                    Change::Link { .. } => 0,
                    Change::Twin(_) => 1,
                    Change::Cords { .. } => 2,
                    Change::Supply { .. } => 3,
                    Change::Strip { .. } => 4,
                }] += 1;
            }
        }
    }
    assert!(seen.iter().all(|n| *n > 20), "every kind of change was tried: {seen:?} of {lines}");
}

/// The panels ask about the design, and the list about its sums. Both mean the same.
#[test]
fn what_is_a_home_is_so_everywhere() {
    let mut homes = 0;
    for (name, document) in designs() {
        let at_home = at_home(&document);
        assert_eq!(at_home, crate::network::is_home(&crate::sums::Sums::new(&document)), "{name}");
        homes += usize::from(at_home);
    }
    assert!(homes > 0);
}

/// Two cores, access switches on one of them, and what hangs on those.
fn office() -> Document {
    let mut document = design(
        "isp:Provider firewall:FW-1 switch:CORE-1 switch:CORE-2 switch:ACC-1 switch:ACC-2 nas:Files",
        "Provider>FW-1 FW-1>CORE-1 FW-1>CORE-2 CORE-1>CORE-2 CORE-1>ACC-1 CORE-1>ACC-2 CORE-2>ACC-1 ACC-1>Files",
    );
    for i in 0..12 {
        let name = format!("PC-{i}");
        add(&mut document, DeviceType::EndUser, &name);
        join(&mut document, "ACC-2", &name);
    }
    document
}

fn titles(advice: &Advice) -> Vec<&str> {
    advice.lines.iter().map(|l| l.title.as_str()).collect()
}

#[test]
fn the_words_say_what_hangs_on_what() {
    let mut document = office();
    let advice = ask(&document);
    assert_eq!(
        titles(&advice),
        [
            "A second firewall beside FW-1",
            "A second link from ACC-2 to CORE-2",
            "A second link from Files to ACC-2"
        ]
    );
    assert_eq!(
        advice.lines[0].says,
        "Today 17 devices lose the internet if FW-1 fails. With this, none does."
    );
    assert_eq!(
        advice.lines[1].says,
        "Today ACC-2 and 12 others lose the internet if CORE-1 fails. With this, they keep it."
    );
    assert_eq!(advice.lines[1].note.as_deref(), Some("Check first that both have a free port."));
    assert_eq!(
        advice.lines[2].says,
        "Today Files loses the internet if ACC-1 fails. With this, it keeps it."
    );
    // Done, it is not said again, and the next one is.
    advice.lines[1].change.apply(&mut document, LengthUnit::Metres);
    assert!(!titles(&ask(&document)).contains(&"A second link from ACC-2 to CORE-2"));
}

#[test]
fn a_link_is_like_the_one_it_backs_up_and_takes_ports_that_are_free() {
    let mut document = office();
    for name in ["ACC-2", "CORE-2"] {
        document.devices.update(name, |d| {
            let port =
                |name: &str, speed: &str| Interface { speed: Some(speed.into()), ..Interface::new(name) };
            d.interfaces = vec![port("Gi1", "1G"), port("Te1", "10G"), port("mgmt0", "10G")];
        });
    }
    for id in document.links.ids().cloned().collect::<Vec<_>>() {
        document
            .links
            .update(id.as_str(), |l| (l.mode, l.vlan) = (Some(LinkMode::Trunk), Some("10,20".into())));
    }
    let line = ask(&document).lines.into_iter().find(|l| l.title.contains("ACC-2 to CORE-2")).unwrap();
    assert_eq!(line.cost, Cost::OnlyCable);
    assert_eq!(line.note.as_deref(), Some("Free for it: Te1 on ACC-2 and Te1 on CORE-2."));
    let added = line.change.apply(&mut document, LengthUnit::Metres);
    let link = document.links.get(added[0].as_str()).unwrap();
    assert_eq!((link.mode.as_ref(), link.vlan.as_deref()), (Some(&LinkMode::Trunk), Some("10,20")));
    let ports = nexmap_rack::joining::link_ports(&document, link).unwrap();
    assert_eq!((ports.0.device_id.as_str(), ports.1.device_id.as_str()), ("ACC-2", "CORE-2"));
}

#[test]
fn the_line_says_what_goes_in_between_or_that_no_port_is_free() {
    // Both in one rack, so that every port they have is known.
    let with = |own: &[(&str, &str)], theirs: &[(&str, &str)]| {
        let mut document = office();
        // Without another switch to go to.
        document.remove_devices(&["ACC-1", "Files"].map(Id::from).into());
        document.racks.insert(Rack { id: "r1".into(), ..Rack::new("Rack 1", 24) });
        for (i, (name, ports)) in [("ACC-2", own), ("CORE-2", theirs)].into_iter().enumerate() {
            document.devices.update(name, |d| {
                (d.rack_id, d.ru, d.ru_span) = (Some("r1".into()), Some(i as i32 + 3), Some(1));
                let port = |(name, kind): &(&str, &str)| Interface {
                    kind: Some((*kind).into()),
                    ..Interface::new(*name)
                };
                d.interfaces = ports.iter().map(port).collect();
            });
        }
        document
    };
    let note = |document: &Document| {
        let line = ask(document).lines.into_iter().find(|l| l.title.contains("ACC-2 to CORE-2")).unwrap();
        (line.cost, line.note.unwrap())
    };
    assert_eq!(
        note(&with(&[("Gi1", "RJ45")], &[("Te1", "SFP+")])),
        (
            Cost::Cable,
            "Between Gi1 on ACC-2 and Te1 on CORE-2 goes something more: copper module, 10G.".into()
        )
    );
    assert_eq!(
        note(&with(&[("Te1", "SFP+")], &[("Te1", "SFP+")])),
        (
            Cost::OnlyCable,
            "Free for it: Te1 on ACC-2 and Te1 on CORE-2. It takes this: direct-attach cable (DAC).".into()
        )
    );
    assert_eq!(
        note(&with(&[("Gi1", "RJ45")], &[("Q1", "QSFP28")])),
        (Cost::Cable, "No free port of ACC-2 goes with a free port of CORE-2.".into())
    );
    // The one port is taken by the link that is there.
    let mut full = with(&[("Gi1", "RJ45")], &[("Gi1", "RJ45"), ("Gi2", "RJ45")]);
    let port = full.devices.get("ACC-2").unwrap().interfaces[0].id.clone();
    let up = full
        .links
        .iter()
        .find(|l| l.touches(&"CORE-1".into()) && l.touches(&"ACC-2".into()))
        .unwrap()
        .id
        .clone();
    let there =
        full.links.iter().find(|l| l.touches(&"CORE-1".into()) && l.touches(&"ACC-2".into())).unwrap();
    let other = there.source_id.clone();
    let spare = Interface::new("Gi9");
    let id = spare.id.clone();
    full.devices.update(other.as_str(), |d| d.interfaces.push(spare));
    full.links.update(up.as_str(), |l| (l.source_iface_id, l.target_iface_id) = (Some(id), Some(port)));
    assert_eq!(
        note(&full),
        (Cost::Cable, "ACC-2 has no free port, so one has to be freed or added first.".into())
    );
}

#[test]
fn a_price_is_told_when_the_design_has_one_and_never_made_up() {
    let mut document = office();
    let note = |document: &Document| ask(document).lines[0].note.clone().unwrap();
    assert!(!note(&document).contains('$'));
    document.devices.update("FW-1", |d| d.price_usd = Some(1250.));
    assert!(note(&document).ends_with("FW-1 is down for $1250."), "{}", note(&document));
    for odd in [0., -5., f64::NAN, f64::INFINITY] {
        document.devices.update("FW-1", |d| d.price_usd = Some(odd));
        assert!(!note(&document).contains('$'), "{odd}");
    }
    // In a rack it says where the second one is safest, and puts it nowhere.
    document.racks.insert(Rack { id: "r1".into(), ..Rack::new("Rack 1", 24) });
    document.devices.update("FW-1", |d| (d.rack_id, d.ru) = (Some("r1".into()), Some(3)));
    let line = &ask(&document).lines[0];
    assert!(line.note.as_deref().unwrap().contains("It is safest in another rack."));
    let added = line.change.apply(&mut document, LengthUnit::Metres);
    assert_eq!(document.devices.get(added[0].as_str()).unwrap().rack_id, None);
}

#[test]
fn a_promise_is_kept_by_whatever_has_the_same_effect() {
    let mut document = office();
    let line = ask(&document).lines.into_iter().find(|l| l.title.contains("ACC-2 to CORE-2")).unwrap();
    assert_eq!(line.to_do(), "Add a second link from ACC-2 to CORE-2");
    assert_eq!(line.today, "ACC-2 and 12 others lose the internet if CORE-1 fails.");
    let promise = line.promise();
    let left = |document: &Document| Today::new(document).left(&promise);
    assert_eq!(left(&document), Some(1));
    // A second cable to the same core is not it.
    join(&mut document, "ACC-2", "CORE-1");
    assert_eq!(left(&document), Some(1));
    // Another core altogether is.
    add(&mut document, DeviceType::Switch, "CORE-3");
    join(&mut document, "CORE-3", "FW-1");
    join(&mut document, "CORE-3", "ACC-2");
    assert_eq!(left(&document), Some(0));
    // Taken off the network it is not kept going, and deleted nobody can say.
    let mut off = document.clone();
    off.links.retain(|l| !l.touches(&"ACC-2".into()));
    assert_eq!(left(&off), Some(1));
    for gone in ["ACC-2", "CORE-1"] {
        let mut without = document.clone();
        without.remove_devices(&[Id::from(gone)].into());
        assert_eq!(left(&without), None);
    }
}

#[test]
fn nothing_goes_round_a_firewall_or_across_to_another_site() {
    let document = design(
        "isp:Provider firewall:OUTER switch:DMZ server:WEB firewall:INNER switch:LAN server:FILES pc:PC",
        "Provider>OUTER OUTER>DMZ DMZ>WEB DMZ>INNER INNER>LAN LAN>FILES LAN>PC",
    );
    for line in ask(&document).lines {
        if let Change::Link { from, to, .. } = &line.change {
            let near = |id: &Id| ["LAN", "FILES", "PC"].contains(&id.as_str());
            let wall = |id: &Id| id.as_str() == "INNER";
            assert!(near(from) == near(to) || wall(from) || wall(to), "{}", line.title);
        }
    }
    // Two offices on one carrier: neither is the other's way out.
    let mut sites = design(
        "cloud:WAN router:R1 switch:S1 server:A1 router:R2 switch:S2 server:A2",
        "WAN>R1 R1>S1 S1>A1 WAN>R2 R2>S2 S2>A2",
    );
    for name in ["R1", "S1", "A1"] {
        sites.devices.update(name, |d| d.location = Some("North".into()));
    }
    let links = ask(&sites).lines.into_iter().filter_map(|l| match l.change {
        Change::Link { from, to, .. } => Some((from, to)),
        _ => None,
    });
    for (from, to) in links {
        assert_eq!(from.as_str().ends_with('1'), to.as_str().ends_with('1'), "{from} to {to}");
    }
}

#[test]
fn a_home_is_told_that_one_router_is_normal() {
    let home = build("home").unwrap();
    let advice = ask(&home);
    assert!(advice.lines.is_empty());
    assert_eq!(
        advice.notes,
        [
            "Nothing needs adding. That so much hangs on Home router is normal at home, and a second one rarely pays."
        ]
    );
}

#[test]
fn a_rule_that_is_kept_is_not_broken_and_a_locked_layer_not_touched() {
    let mut document = office();
    document
        .custom_rules
        .insert(CustomRule { ..nexmap_engine::rules::make_rule(RuleKind::Count, "firewall", "", 1) });
    assert!(titles(&ask(&document)).contains(&"A second firewall beside FW-1"));
    // Every device has an address, and the rule says so: the second one gets one too.
    document.subnets.insert(Subnet::new("10.0.0.0/24"));
    let all: Vec<Id> = document.devices.ids().cloned().collect();
    for (i, id) in all.iter().enumerate() {
        document.devices.update(id.as_str(), |d| d.management_ip = Some(format!("10.0.0.{}", i + 10)));
    }
    document.invariants.push(nexmap_engine::rules::BuiltIn::EveryDeviceAddressed.id().into());
    let advice = ask(&document);
    let line = advice.lines.iter().find(|l| l.title.contains("firewall")).unwrap();
    let added = line.change.apply(&mut document, LengthUnit::Metres);
    assert!(document.devices.get(added[0].as_str()).unwrap().management_ip.is_some());
    let mut locked = office();
    let only = layer(&locked);
    locked.layers.update(only.as_str(), |l| l.locked = true);
    assert!(ask(&locked).lines.is_empty());
}

#[test]
fn a_spare_supply_goes_to_the_other_feed() {
    let mut document = racked();
    strip(&mut document, "PDU-A", PowerFeed::A, 8);
    strip(&mut document, "PDU-B", PowerFeed::B, 8);
    unit(&mut document, "File store", 5, 2);
    unit(&mut document, "Old box", 7, 1);
    let advice = look(&document, Scope::Racks, &|| false, &mut |_| {}).unwrap();
    let line = &advice.lines[0];
    assert_eq!(line.title, "Plug the second supply of File store into feed B");
    assert_eq!(line.says, "Today File store goes dark if feed A fails. With this, it stays on.");
    assert_eq!((line.cost, line.note.as_deref()), (Cost::Nothing, Some("There is a free outlet.")));
    line.change.apply(&mut document, LengthUnit::Metres);
    let failures = analyse(&document, Focus::default()).failures;
    assert!(failures.iter().all(|f| !f.dark.contains_key("File store")));
    // What is left has one supply, and nobody is told to buy something for it.
    let advice = look(&document, Scope::Racks, &|| false, &mut |_| {}).unwrap();
    assert!(advice.lines.is_empty());
    assert_eq!(
        advice.notes,
        [
            "1 device goes dark if its feed fails, and no single change helps that. Only gear with two power supplies, or in a transfer switch, stays on."
        ]
    );
}

#[test]
fn a_cord_that_is_recorded_is_moved_to_a_free_outlet() {
    let mut document = racked();
    strip(&mut document, "PDU-A", PowerFeed::A, 4);
    strip(&mut document, "PDU-B", PowerFeed::B, 4);
    unit(&mut document, "HOST", 5, 2);
    let outlet = |document: &Document, strip: &str, n: usize| PortRef {
        device_id: strip.into(),
        iface_id: document.devices.get(strip).unwrap().interfaces[n].id.clone(),
    };
    for n in 0..2 {
        let inlet = document.devices.get("HOST").unwrap().interfaces[n].id.clone();
        let from = PortRef { device_id: "HOST".into(), iface_id: inlet };
        let to = outlet(&document, "PDU-A", n);
        document.rack_cables.insert(RackCable::new(from, to, "#000"));
    }
    let advice = ask(&document);
    assert_eq!(advice.lines[0].cost, Cost::Nothing);
    advice.lines[0].change.apply(&mut document, LengthUnit::Metres);
    let on =
        |strip: &str| document.rack_cables.iter().filter(|c| c.b_end.device_id.as_str() == strip).count();
    assert_eq!((on("PDU-A"), on("PDU-B")), (1, 1));
}

#[test]
fn a_strip_is_told_for_the_feed_that_has_none_and_a_network_that_goes_with_it() {
    let mut document = racked();
    strip(&mut document, "PDU-A", PowerFeed::A, 8);
    unit(&mut document, "FW-1", 5, 2);
    document.devices.update("FW-1", |d| d.device_type = DeviceType::Firewall);
    for (kind, name) in
        [(DeviceType::Isp, "Provider"), (DeviceType::Switch, "SW-1"), (DeviceType::EndUser, "Desk")]
    {
        add(&mut document, kind, name);
    }
    for (a, b) in [("Provider", "FW-1"), ("FW-1", "SW-1"), ("SW-1", "Desk")] {
        join(&mut document, a, b);
    }
    let advice = look(&document, Scope::Racks, &|| false, &mut |_| {}).unwrap();
    let line = &advice.lines[0];
    assert_eq!(line.title, "A power strip on feed B in Rack 1");
    assert_eq!(
        line.says,
        "Today FW-1 goes dark if feed A fails, and SW-1 and Desk lose the internet with it. With this, all of them keep going."
    );
    assert_eq!(line.note.as_deref(), Some("The second supply of FW-1 goes in it."));
}

#[test]
fn it_stops_when_nobody_waits_any_more() {
    let document = office();
    let left = std::cell::Cell::new(0_usize);
    let mut done = false;
    for allowed in 0..200 {
        left.set(allowed);
        let stop = || left.replace(left.get().saturating_sub(1)) == 0;
        done |= look(&document, Scope::Everything, &stop, &mut |_| {}).is_some();
        assert!(allowed > 0 || !done);
    }
    assert!(done);
}

fn without_power(document: &Document) -> HashSet<Id> {
    let [a, _] = analyse(document, Focus::default()).failures;
    a.dark.into_iter().filter(|(_, why)| *why == DarkReason::Unpowered).map(|(id, _)| id).collect()
}

/// Tries every change to the power there is, one by one on a copy, and names one by which fewer
/// devices go dark when a feed fails, with nothing dark or lost that is not today.
fn by_force(document: &Document) -> Option<String> {
    let supplies = |d: &Device, empty: bool| {
        d.parts.iter().filter(|p| p.kind == PartKind::Supply && p.is_empty() == empty).count()
    };
    let today = feeds(document, &StressTest::new(document));
    if today.iter().all(|(dark, _)| dark.is_empty()) {
        return None;
    }
    let mut all = Vec::new();
    for rack in document.racks.iter().map(|r| r.id.clone()) {
        let gear = || document.devices.iter().filter(|d| d.rack_id.as_ref() == Some(&rack));
        let twice: Vec<Id> = gear().filter(|d| supplies(d, false) > 1).map(|d| d.id.clone()).collect();
        for feed in Feed::BOTH {
            // A cord goes over to this feed only from gear that hangs on the other.
            let other = &today[feed.other() as usize].0;
            let over: Vec<Id> = twice.iter().filter(|id| other.contains(*id)).cloned().collect();
            let sets = || over.iter().map(|id| vec![id.clone()]).chain([over.clone()]);
            for devices in sets() {
                all.push(Change::Cords { rack: rack.clone(), feed, devices });
            }
            for devices in sets().chain([Vec::new()]) {
                all.push(Change::Strip { rack: rack.clone(), feed, devices });
            }
            for d in gear().filter(|d| supplies(d, true) > 0 && supplies(d, false) > 0) {
                all.push(Change::Supply { rack: rack.clone(), feed, device: d.id.clone() });
            }
        }
    }
    let none = without_power(document);
    all.into_iter().find_map(|change| {
        let mut after = document.clone();
        change.apply(&mut after, LengthUnit::Metres);
        let then = feeds(&after, &StressTest::new(&after));
        let there = |id: &&Id| document.devices.contains(id.as_str()) && !none.contains(*id);
        // What has no power at all any more does not go dark, and is no better.
        if !without_power(&after).is_subset(&none) {
            return None;
        }
        let holds = today.iter().zip(&then).all(|((dark, cut), (then_dark, then_cut))| {
            then_dark.iter().filter(there).all(|id| dark.contains(id))
                && then_cut.iter().filter(there).all(|id| dark.contains(id) || cut.contains(id))
        });
        let fewer =
            today.iter().zip(&then).any(|((dark, _), (then, _))| dark.iter().any(|id| !then.contains(id)));
        (holds && fewer).then(|| format!("{change:?}"))
    })
}

/// Holds what is said when nothing helps against every change to the power, and what is said of
/// gear without power against the test of a feed. Returns whether there was the one and the other.
fn holds_that_nothing_helps(document: &Document, what: &str) -> [usize; 2] {
    const SAID: [&str; 3] =
        ["no single change helps", "Nothing single would", "Nothing would make this safer"];
    let none = without_power(document);
    let mut said = String::new();
    for scope in [Scope::Racks, Scope::Everything] {
        let Advice { lines, notes } = look(document, scope, &|| false, &mut |_| {}).unwrap();
        said += &notes.join(" ");
        said += " ";
        // The lines come first that give power to what has none, and need no other word.
        let first = lines.iter().take_while(|line| !line.wakes.is_empty()).count();
        assert!(lines[first..].iter().all(|line| line.wakes.is_empty()), "{what}");
        let told: HashSet<Id> = lines.iter().flat_map(|line| line.wakes.iter().cloned()).collect();
        if !none.is_empty() && told == none {
            assert!(!said.contains("no power even now"), "{what}: {said}");
            continue;
        }
        // Gear without power today comes first, and with the number that the test of a feed shows.
        let who = match none.iter().next() {
            None => {
                assert!(!said.contains("no power even now"), "{what}: {said}");
                continue;
            }
            Some(id) if none.len() == 1 => {
                format!("{} has", display_name(document.devices.get(id.as_str()).unwrap()))
            }
            _ => format!("{} devices have", none.len()),
        };
        assert!(notes[0].starts_with(&format!("{who} no power even now")), "{what}: {said}");
        let see = analyse(document, Focus::default()).suggestions;
        let see =
            see.iter().any(|s| s.id.starts_with("pdu-") && s.objects.iter().any(|id| none.contains(id)));
        assert_eq!(notes[0].contains("See Suggestions"), see, "{what}: {said}");
        let never = ["Nothing goes dark here", "nothing to add", "Nothing needs adding"];
        for words in SAID.iter().chain(&never) {
            assert!(!said.contains(words), "{what}: {said}");
        }
    }
    if !SAID.iter().any(|words| said.contains(words)) {
        return [0, usize::from(!none.is_empty())];
    }
    if let Some(change) = by_force(document) {
        panic!("{what}: {said}\nBut this helps: {change}");
    }
    [1, 0]
}

/// When it is said that nothing helps, nothing does, for the power as well.
#[test]
fn where_nothing_is_said_to_help_every_change_to_the_power_was_no_good() {
    let (mut held, mut without) = (0, 0);
    let mut hold = |document: &Document, what: &str| {
        let [nothing, unpowered] = holds_that_nothing_helps(document, what);
        (held, without) = (held + nothing, without + unpowered);
    };
    for (what, document) in designs() {
        if !document.racks.is_empty() {
            hold(&document, &what);
        }
    }
    let mut dice = Dice(std::env::var("NEXMAP_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(7));
    for case in 0..600 {
        // Each third one has a rack.
        let document = random(&mut dice, case * 3);
        hold(&document, &format!("drawn by chance, {case}"));
    }
    assert!(held > 60 && without > 100, "{held} {without}");
}

/// The one firewall goes dark with feed A, so what a strip keeps on has no way out all the same.
/// It stays on, and that is what is said.
#[test]
fn gear_that_stays_on_counts_also_while_its_way_out_is_dark() {
    let in_racks = |document: &Document| look(document, Scope::Racks, &|| false, &mut |_| {}).unwrap();
    let mut document = examples::office();
    // Two have no power today, and that goes first.
    let wake = in_racks(&document).lines.remove(0);
    assert_eq!(wake.title, "A power strip on feed A in Rack 1");
    assert_eq!(wake.says, "Today File server and Backup host have no power. With this, they are on.");
    assert_eq!(wake.note.as_deref(), Some("The cords for feed A have no outlet yet."));
    let line = in_racks(&document).lines.remove(1);
    assert_eq!(line.title, "A power strip on feed B in Rack 1");
    assert_eq!(
        line.says,
        "Today Switch 1 and 3 others go dark if feed A fails. With this, they stay on. They still lose the internet, because what they depend on goes dark too."
    );
    assert_eq!(line.note.as_deref(), Some("The second supplies of 4 devices go in it."));
    assert_eq!((line.worth, line.dark.len(), line.still.len()), (0, 4, 4));
    // In the whole answer it comes after all that saves the way out.
    let all = ask(&document).lines;
    assert_eq!(all.len(), MOST);
    assert!(all[0] == wake && all[1..].iter().all(|l| l.worth > 0) && !all.contains(&line));
    // With a second firewall the same strip saves the way out too.
    let mut two = document.clone();
    all.iter().find(|l| l.title.contains("firewall")).unwrap().change.apply(&mut two, LengthUnit::Metres);
    assert!(in_racks(&two).lines[1].says.ends_with("With this, all of them keep going."));
    // The strip leaves outlets on feed A for two that had none, and their second cords go over.
    line.change.apply(&mut document, LengthUnit::Metres);
    let line = in_racks(&document).lines.remove(0);
    assert_eq!(line.title, "Plug the second supplies of 2 devices in Rack 1 into feed B");
    line.change.apply(&mut document, LengthUnit::Metres);
    let end = in_racks(&document);
    assert!(end.lines.is_empty());
    assert_eq!(
        end.notes,
        [
            "1 device goes dark if its feed fails, and no single change helps that. Only gear with two power supplies, or in a transfer switch, stays on."
        ]
    );
    assert_eq!(by_force(&document), None);
}

/// A strip on each feed, and more units than outlets. The strip that they need is offered.
#[test]
fn gear_that_has_no_power_today_is_said_first() {
    let racks = |document: &Document| look(document, Scope::Racks, &|| false, &mut |_| {}).unwrap();
    let both = |document: &Document| {
        let racks = racks(document);
        assert!(racks.lines.is_empty());
        assert_eq!(racks.notes, ask(document).notes);
        racks.notes
    };
    let mut document = racked();
    assert_eq!(both(&document), ["There is nothing here yet that needs power."]);
    strip(&mut document, "PDU-A", PowerFeed::A, 8);
    strip(&mut document, "PDU-B", PowerFeed::B, 8);
    for n in 1..=8 {
        unit(&mut document, &format!("Server {n}"), 20 - n, 2);
        document.devices.update(&format!("Server {n}"), |d| d.power_feed = Some(PowerFeed::Both));
    }
    assert_eq!(both(&document), ["Nothing goes dark here, whichever feed fails. There is nothing to add."]);
    for (n, first) in [
        (9, "Today Server 9 has no power. With this, it is on."),
        (10, "Today Server 9 and Server 10 have no power. With this, they are on."),
    ] {
        unit(&mut document, &format!("Server {n}"), 20 - n, 2);
        document.devices.update(&format!("Server {n}"), |d| d.power_feed = Some(PowerFeed::Both));
        let said = racks(&document);
        assert_eq!(said.lines[0].title, "A power strip on feed A in Rack 1");
        assert_eq!((said.lines[0].says.as_str(), said.lines[0].wakes.len() as i32), (first, n - 8));
        assert_eq!(said.lines[0].note.as_deref(), Some("The cords for feed A have no outlet yet."));
        assert_eq!(ask(&document).lines[0], said.lines[0]);
        let mut then = document.clone();
        said.lines[0].change.apply(&mut then, LengthUnit::Metres);
        assert!(without_power(&then).is_empty());
    }
    // The same without the strip on feed B.
    document.devices.remove("PDU-B");
    let said = racks(&document);
    assert!(!said.lines[0].wakes.is_empty() && said.notes.iter().all(|n| !n.contains("no power even now")));
}

/// The strip for a dark firewall was left out, as the whole network would then hang on a feed.
/// It has no way out today either.
#[test]
fn a_firewall_without_power_gets_its_strip_first() {
    let mut document = racked();
    strip(&mut document, "PDU-A", PowerFeed::A, 8);
    strip(&mut document, "PDU-B", PowerFeed::B, 8);
    for n in 1..=8 {
        unit(&mut document, &format!("Server {n}"), 20 - n, 2);
        document.devices.update(&format!("Server {n}"), |d| d.power_feed = Some(PowerFeed::Both));
    }
    unit(&mut document, "Firewall 1", 3, 1);
    document.devices.update("Firewall 1", |d| d.device_type = DeviceType::Firewall);
    let line = Device {
        id: "Internet".into(),
        name: "Internet".into(),
        ..Device::new(DeviceType::Isp, 0., 0., "l".into())
    };
    document.devices.insert(line);
    document.links.insert(Link::new("Internet".into(), "Firewall 1".into(), "l".into()));
    for n in 1..=8 {
        document.links.insert(Link::new(
            "Firewall 1".into(),
            format!("Server {n}").as_str().into(),
            "l".into(),
        ));
    }
    let racks = look(&document, Scope::Racks, &|| false, &mut |_| {}).unwrap();
    for lines in [&racks.lines, &ask(&document).lines] {
        assert_eq!(lines[0].title, "A power strip on feed A in Rack 1");
        assert_eq!(lines[0].says, "Today Firewall 1 has no power. With this, it is on.");
    }
    let second = &ask(&document).lines[1];
    assert_eq!(
        second.says,
        "Firewall 1 has no power today. Once it has, 8 devices lose the internet if Firewall 1 fails. With this, none does."
    );
    hold(&document, "a dark firewall");
}

#[test]
fn a_single_unit_that_does_not_say_its_supplies_is_named() {
    let mut document = racked();
    strip(&mut document, "PDU-A", PowerFeed::A, 8);
    unit(&mut document, "fw-02", 5, 0);
    let notes = ask(&document).notes;
    assert_eq!(
        notes,
        [
            "1 device goes dark if its feed fails, and by what is drawn no single change helps that. Only gear with two power supplies, or in a transfer switch, stays on.",
            "fw-02 does not say how many power supplies it has. If it has two, choose A and B under Power."
        ]
    );
}

/// Without a strip and with all of it on feed A, nobody knows whether there is a feed B.
#[test]
fn a_feed_that_nobody_has_drawn_is_asked_about() {
    let mut document = racked();
    unit(&mut document, "File store", 5, 2);
    unit(&mut document, "Old box", 7, 1);
    let advice = look(&document, Scope::Racks, &|| false, &mut |_| {}).unwrap();
    assert!(advice.lines.is_empty());
    assert_eq!(
        advice.notes,
        [
            "2 devices go dark if their feed fails. 1 of them has or could have two power supplies, but nothing there says that there is a second feed. If there is one, draw a power strip on each."
        ]
    );
}

/// A campus of 2,000 devices: two cores, 20 floors with two switches each, and desks. Every
/// other floor hangs on one core.
fn campus(devices: usize) -> Document {
    let mut document = design(
        "isp:Provider firewall:FW-1 switch:CORE-1 switch:CORE-2",
        "Provider>FW-1 FW-1>CORE-1 FW-1>CORE-2 CORE-1>CORE-2",
    );
    let mut floor = 0;
    while document.devices.len() < devices {
        floor += 1;
        let name = format!("ACC-{floor}");
        add(&mut document, DeviceType::Switch, &name);
        join(&mut document, "CORE-1", &name);
        if floor % 2 == 0 {
            join(&mut document, "CORE-2", &name);
        }
        for i in 0..if floor % 7 == 0 { 3 } else { 40 } {
            let kind = [DeviceType::EndUser, DeviceType::IpPhone, DeviceType::Server, DeviceType::Camera]
                [i % 4]
                .clone();
            let desk = format!("D{floor}-{i}");
            add(&mut document, kind, &desk);
            join(&mut document, &name, &desk);
        }
    }
    document
}

#[test]
#[ignore = "only means something in a release build"]
fn two_thousand_devices_take_less_than_a_second() {
    for devices in [200, 2000, 5000] {
        let document = campus(devices);
        let start = std::time::Instant::now();
        drop(sums::Sums::new(&document));
        println!("{devices} devices: today {:.0?}", start.elapsed());
        let start = std::time::Instant::now();
        let mut first = None;
        let advice = look(&document, Scope::Everything, &|| false, &mut |_| {
            first.get_or_insert_with(|| start.elapsed());
        });
        let all = start.elapsed();
        println!("{devices} devices: first {first:.0?}, all {all:.0?}");
        for line in advice.unwrap().lines {
            println!("  {}: {}", line.title, line.says);
        }
        assert!(devices > 2000 || all.as_millis() < 1000, "{all:?}");
    }
    // The same without a way out, where more has to be tried for real.
    let mut inside = campus(2000);
    inside.remove_devices(&["Provider", "FW-1"].map(Id::from).into());
    let start = std::time::Instant::now();
    let lines = look(&inside, Scope::Everything, &|| false, &mut |_| {}).unwrap().lines.len();
    println!("{} devices and no way out: {:.0?}, {lines} lines", inside.devices.len(), start.elapsed());
    assert!(start.elapsed().as_millis() < 1000);
    // A hall of 100 racks, with every spare supply on the wrong feed.
    let mut hall = Document::new("Hall");
    for r in 0..100 {
        let mut one = racked();
        strip(&mut one, "PDU-A", PowerFeed::A, 48);
        strip(&mut one, "PDU-B", PowerFeed::B, 48);
        (0..18).for_each(|u| unit(&mut one, &format!("U{u}"), u + 1, 2));
        for device in one.devices.iter() {
            let id: Id = format!("{r}-{}", device.id).into();
            hall.devices.insert(Device {
                id,
                rack_id: Some(format!("r{r}").as_str().into()),
                ..device.clone()
            });
        }
        let name = format!("r{r}");
        hall.racks.insert(Rack { id: name.as_str().into(), ..Rack::new(name, 24) });
    }
    let start = std::time::Instant::now();
    let advice = look(&hall, Scope::Everything, &|| false, &mut |_| {}).unwrap();
    println!("{} devices in 100 racks: {:.0?}", hall.devices.len(), start.elapsed());
    assert!(!advice.lines.is_empty() && start.elapsed().as_millis() < 1000);
}

/// Every design there is to ask about: templates, rooms, and what somebody could draw.
fn designs() -> Vec<(String, Document)> {
    let mut all: Vec<(String, Document)> =
        TEMPLATES.iter().map(|t| (t.key.to_owned(), build(t.key).unwrap())).collect();
    for room in rooms::ready() {
        all.push((room.key().to_owned(), room.document(LengthUnit::Metres)));
        let both = room.on_both_sides(LengthUnit::Metres);
        all.extend(both.map(|document| (format!("{} on both sides", room.key()), document)));
    }
    let samples = [
        ("home", examples::home as fn() -> Document),
        ("office", examples::office),
        ("bare", examples::bare),
        ("three devices", sizes::three_devices),
        ("a home", sizes::home),
        ("small office", sizes::small_office),
        ("lab", sizes::lab),
        ("larger lab", sizes::larger_lab),
        ("an office", sizes::office),
        ("three sites", sizes::three_sites),
        ("data hall", sizes::data_hall),
        ("awkward", sizes::awkward),
        ("one network", sizes::one_network),
        ("forty networks", sizes::forty_networks),
    ];
    all.extend(samples.map(|(name, make)| (format!("sample {name}"), make())));
    let mut dice = Dice(41);
    all.extend((0..800).map(|case| (format!("case {case}"), random(&mut dice, case))));
    all
}

#[test]
fn what_health_calls_a_single_point_gets_a_step_or_is_named() {
    let (mut steps, mut named) = (0, 0);
    for (what, document) in designs() {
        let advice = ask(&document);
        // The provider's box is not ours to buy twice.
        let ours = |id: &Id| !sums::is_theirs(&document.devices.get(id.as_str()).unwrap().device_type);
        let weak = nexmap_plan::resilience::single_points(&document);
        let Some(worst) = weak.iter().find(|w| ours(&w.device)).or(weak.first()) else { continue };
        let on_network = |line: &&Line| matches!(line.change, Change::Link { .. } | Change::Twin(_));
        if advice.lines.iter().any(|line| on_network(&line)) {
            steps += 1;
            continue;
        }
        named += 1;
        let words = advice.notes.join(" ");
        let named = |id: &Id| words.contains(&document.devices.get(id.as_str()).unwrap().name);
        let right =
            if ours(&worst.device) { named(&worst.device) } else { weak.iter().any(|w| named(&w.device)) };
        assert!(right, "{what}: {worst:?}\n{words}");
    }
    assert!(steps > 100 && named > 20, "{steps} and {named}");
}

#[test]
fn a_second_core_is_for_machines_without_a_free_port_too() {
    let room = rooms::ready().into_iter().find(|r| r.key() == "server-room").unwrap();
    let document = room.on_both_sides(LengthUnit::Metres).unwrap();
    let advice = ask(&document);
    assert_eq!(
        titles(&advice),
        [
            "A second switch beside core-01",
            "A second firewall beside fw-01",
            "A second cable from core-01 to fw-01"
        ]
    );
    let line = &advice.lines[0];
    assert_eq!(line.says, "Today 6 devices lose their way out if core-01 fails. With this, none does.");
    let note = line.note.as_deref().unwrap();
    assert!(
        note.ends_with(
            "esxi-01 and 2 others have no free port, but two cables to core-01 each: one of them can go to the second device instead."
        ),
        "{note}"
    );
    // It is what Health does, and takes the weak point away.
    let mut after = document.clone();
    line.change.apply(&mut after, LengthUnit::Metres);
    let left: Vec<Id> =
        nexmap_plan::resilience::single_points(&after).into_iter().map(|p| p.device).collect();
    let left: Vec<&str> =
        left.iter().map(|id| after.devices.get(id.as_str()).unwrap().name.as_str()).collect();
    // The load balancer behind the firewall is no way out, so the firewall is left, and said.
    assert_eq!(left, ["fw-01"]);
    assert_eq!(titles(&ask(&after))[0], "A second firewall beside fw-01");
}

#[test]
fn a_small_step_is_told_where_there_is_no_better_one() {
    // The router is the way out by itself, and has one neighbour.
    let document = design("router:R switch:SW server:S1 server:S2", "R>SW SW>S1 SW>S2");
    assert_eq!(titles(&ask(&document))[0], "A second router beside R");
    let room = rooms::ready().into_iter().find(|r| r.key() == "home-lab").unwrap();
    let advice = ask(&room.on_both_sides(LengthUnit::Metres).unwrap());
    assert_eq!(titles(&advice)[0], "A second router beside edge-rtr", "{advice:#?}");
}

#[test]
fn the_reason_why_nothing_helps_is_that_of_the_design() {
    let notes = |document: &Document| ask(document).notes.join(" ");
    let desks = design(
        "isp:Provider switch:SW end-user:PC phone:Phone server:S point-of-sale:Till",
        "Provider>SW SW>PC SW>Phone Provider>S SW>Till",
    );
    assert_eq!(
        notes(&desks),
        "Nothing single would make this safer. PC and 2 others still hang on SW. Each of them has one cable by nature. All of it still hangs on Provider. A second provider is a contract and nothing to draw."
    );
    let host = design("isp:Provider server:Host server:S1 server:S2", "Provider>Host Host>S1 Host>S2");
    assert_eq!(
        notes(&host),
        "Nothing single would make this safer. S1 and S2 still hang on Host. A second server does not take over from Host by a cable alone. All of it still hangs on Provider. A second provider is a contract and nothing to draw."
    );
}

/// PCs on a switch of their own were offered a second switch, with two cables on each PC.
#[test]
fn a_second_one_is_offered_only_where_something_takes_two_cables() {
    let offered = |devices, links, name: &str| {
        let document = design(devices, links);
        let device = document.devices.iter().find(|d| d.name == name).unwrap().id.clone();
        Twins::new(&document).help(&device)
    };
    assert!(!offered("switch:SW end-user:P1 end-user:P2 printer:P3", "SW>P1 SW>P2 SW>P3", "SW"));
    assert!(!offered("server:S switch:SW end-user:P1 end-user:P2", "S>SW SW>P1 SW>P2", "SW"));
    assert!(offered("router:R switch:SW server:S end-user:P1", "R>SW SW>S SW>P1", "SW"));
    assert!(offered("isp:Provider firewall:FW switch:SW", "Provider>FW FW>SW", "FW"));
    assert!(offered("router:R switch:SW end-user:P1", "R>SW SW>P1", "R"));
    // With two above it that hold on to each other, only the desks hang on it.
    let two = "firewall:FW switch:C1 switch:C2 switch:SW server:S end-user:P1 end-user:P2";
    let links = "FW>C1 FW>C2 C1>S C2>S C1>SW C2>SW SW>P1 SW>P2";
    assert!(!offered(two, links, "SW"));
}
