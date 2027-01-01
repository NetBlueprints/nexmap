//! The order to start things in after a power cut, held against the design itself.

#![allow(clippy::unwrap_used)]

use std::collections::{HashMap, HashSet};

use nexmap_model::*;
use nexmap_running::plan::{Ask, Design, Key};

struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n.max(1)
    }
}

fn random(dice: &mut Dice) -> Document {
    let mut d = Document::new("x");
    let layer = d.layers.at(0).unwrap().id.clone();
    let machines = 1 + dice.roll(4);
    for i in 0..machines {
        let own = Device::new(DeviceType::Server, 0., 0., layer.clone());
        let status = [None, None, None, Some(Lifecycle::Planned)][dice.roll(4)].clone();
        d.devices.insert(Device { id: format!("d{i}").into(), name: format!("d{i}"), status, ..own });
    }
    let count = 2 + dice.roll(8);
    for i in 0..count {
        let target = |dice: &mut Dice| match dice.roll(5) {
            0 => Target::device(format!("d{}", dice.roll(machines)).into()),
            _ => Target::service(format!("s{}", dice.roll(count)).into()),
        };
        let mut runs_on = Vec::new();
        for _ in 0..[1, 1, 1, 2, 0][dice.roll(5)] {
            let on = match dice.roll(4) {
                0 if i > 0 => Target::service(format!("s{}", dice.roll(i)).into()),
                _ => Target::device(format!("d{}", dice.roll(machines)).into()),
            };
            runs_on.push(on);
        }
        let mut needs = Vec::new();
        for _ in 0..dice.roll(3) {
            let any: Vec<Target> = (0..1 + dice.roll(2)).map(|_| target(dice)).collect();
            needs.push(Need { optional: (dice.roll(6) == 0).then_some(true), ..Need::new(any) });
        }
        let start_order =
            [None, None, Some(StartOrder::First), Some(StartOrder::Soon), Some(StartOrder::Later)]
                [dice.roll(5)]
            .clone();
        let name = format!("s{i}");
        d.services.insert(Service {
            id: name.clone().into(),
            runs_on,
            needs,
            start_order,
            ..Service::new(name)
        });
    }
    d
}

/// What each waits for, read from the design and not from what NexMap makes of it.
fn waits(d: &Document) -> HashMap<String, Vec<String>> {
    let name = |t: &Target| t.id.as_ref().map(Id::to_string);
    d.services
        .iter()
        .map(|s| {
            let needs = s.needs.iter().filter(|n| !n.is_optional()).flat_map(|n| &n.any_of);
            (s.name.clone(), s.runs_on.iter().chain(needs).filter_map(name).collect())
        })
        .collect()
}

#[test]
fn nothing_is_started_before_what_it_needs() {
    let (mut wrong, mut orders, mut twice) = (Vec::new(), 0, 0);
    let rounds = std::env::var("ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(4000u64);
    for seed in 1..rounds {
        let d = random(&mut Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1));
        let waits = waits(&d);
        let design = Design::new(&d);
        for machine in d.devices.iter() {
            let Some(ask) = Ask::new(&design, &[Key::Device(machine.id.clone())]) else { continue };
            let order: Vec<String> =
                ask.back(&design).into_iter().map(|i| design.things[i].name.to_string()).collect();
            let at: HashMap<&String, usize> = order.iter().enumerate().map(|(i, n)| (n, i)).collect();
            twice += usize::from(at.len() != order.len());
            orders += 1;
            let next = |n: &String| waits.get(n).into_iter().flatten().filter(|to| at.contains_key(*to));
            for own in &order {
                for first in next(own).filter(|f| *f != own && at[*f] > at[own]) {
                    // In a circle none is the first.
                    let (mut seen, mut todo) = (HashSet::new(), vec![first]);
                    while let Some(n) = todo.pop() {
                        if seen.insert(n) {
                            todo.extend(next(n));
                        }
                    }
                    if !seen.contains(own) {
                        wrong.push((
                            d.services.len(),
                            format!(
                                "seed {seed}, {} off: {own} before {first}: {order:?} {waits:?}",
                                machine.name
                            ),
                        ));
                    }
                }
            }
        }
    }
    wrong.sort();
    assert!(wrong.is_empty(), "{} of {orders} are wrong: {}", wrong.len(), wrong[0].1);
    assert_eq!(twice, 0);
}

/// Sign-in and the database need each other, and the database needs its storage. Whichever of the two
/// is wished to be first, the storage comes before both.
#[test]
fn what_a_circle_needs_comes_before_all_of_it() {
    let mut wrong = Vec::new();
    for wished in ["sign-in", "database"] {
        for swapped in [false, true] {
            let mut d = Document::new("Shop");
            let layer = d.layers.at(0).unwrap().id.clone();
            let own = Device::new(DeviceType::Server, 0., 0., layer);
            d.devices.insert(Device { id: "srv".into(), name: "srv".into(), ..own });
            let mut all = vec![
                ("sign-in", vec!["database"]),
                ("database", vec!["sign-in", "storage"]),
                ("storage", vec![]),
            ];
            if swapped {
                all.reverse();
            }
            for (name, needs) in all {
                d.services.insert(Service {
                    id: name.into(),
                    runs_on: vec![Target::device("srv".into())],
                    needs: needs.iter().map(|n| Need::new([Target::service((*n).into())])).collect(),
                    start_order: (name == wished).then_some(StartOrder::First),
                    ..Service::new(name)
                });
            }
            let design = Design::new(&d);
            let ask = Ask::new(&design, &[Key::Device("srv".into())]).unwrap();
            let order: Vec<&str> = ask.back(&design).into_iter().map(|i| &*design.things[i].name).collect();
            let at = |name: &str| order.iter().position(|n| *n == name).unwrap();
            if at("storage") > at("database").min(at("sign-in")) {
                wrong.push(format!("{wished} first: {order:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What is said of a wish that gives way is true: of two that need each other none is before the other,
/// but what both need is before them.
#[test]
fn a_wish_in_a_circle_is_told_as_it_is() {
    let mut d = Document::new("Shop");
    let layer = d.layers.at(0).unwrap().id.clone();
    let own = Device::new(DeviceType::Server, 0., 0., layer);
    d.devices.insert(Device { id: "srv".into(), name: "srv".into(), ..own });
    for (name, needs, wish) in [
        ("sign-in", vec!["database"], StartOrder::First),
        ("database", vec!["sign-in", "storage"], StartOrder::Later),
        ("storage", vec![], StartOrder::Soon),
    ] {
        d.services.insert(Service {
            id: name.into(),
            runs_on: vec![Target::device("srv".into())],
            needs: needs.iter().map(|n| Need::new([Target::service((*n).into())])).collect(),
            start_order: Some(wish),
            ..Service::new(name)
        });
    }
    let said = |d: &Document| {
        let design = Design::new(d);
        Ask::new(&design, &[Key::Device("srv".into())]).unwrap().wish_words(&design)
    };
    assert_eq!(
        said(&d).unwrap(),
        "You said that storage is to come soon, but sign-in is to come first and needs it. So storage is started before sign-in."
    );
    d.services.update("storage", |s| s.start_order = None);
    assert_eq!(said(&d), None);
}

/// Long chains and large circles, each with a wish at its far end, take no time worth speaking of.
#[test]
fn a_large_circle_has_an_order_too() {
    let mut d = Document::new("Large");
    let layer = d.layers.at(0).unwrap().id.clone();
    let own = Device::new(DeviceType::Server, 0., 0., layer);
    d.devices.insert(Device { id: "srv".into(), name: "srv".into(), ..own });
    let count = 3000;
    for i in 0..2 * count {
        // The first half goes round, the second is a chain that the circle needs.
        let next = if i + 1 == count { vec![0, count] } else { vec![i + 1] };
        let needs = next.into_iter().filter(|n| *n < 2 * count);
        d.services.insert(Service {
            id: format!("s{i}").into(),
            runs_on: vec![Target::device("srv".into())],
            needs: needs.map(|n| Need::new([Target::service(format!("s{n}").into())])).collect(),
            start_order: (i == 0).then_some(StartOrder::First),
            ..Service::new(format!("s{i}"))
        });
    }
    let design = Design::new(&d);
    let ask = Ask::new(&design, &[Key::Device("srv".into())]).unwrap();
    let start = std::time::Instant::now();
    let order = ask.back(&design);
    println!("{:?}", start.elapsed());
    let names: Vec<&str> = order.iter().map(|i| &*design.things[*i].name).collect();
    assert_eq!(names.len(), 2 * count + 1);
    assert_eq!(names[1], format!("s{}", 2 * count - 1), "the end of the chain comes first");
    assert_eq!(names[count], format!("s{count}"), "and the circle after all of it");
}

#[test]
fn the_typed_list_leaves_open_names_and_wishes() {
    let mut d = Document::new("Shop");
    let layer = d.layers.at(0).unwrap().id.clone();
    let own = Device::new(DeviceType::Server, 0., 0., layer);
    d.devices.insert(Device { id: "srv".into(), name: "srv".into(), ..own });
    let on = || vec![Target::device("srv".into())];
    d.services.insert(Service { id: "db".into(), runs_on: on(), ..Service::new("database") });
    let open = Need { named: Some("the old box".into()), ..Need::new([]) };
    d.services.insert(Service {
        id: "wiki".into(),
        runs_on_named: Some("vm-7".into()),
        needs: vec![open, Need::new([Target::service("db".into())])],
        priority: Some("gold".into()),
        start_order: Some(StartOrder::Soon),
        ..Service::new("wiki")
    });
    let list = nexmap_running::typed::write(&d);
    for text in
        [list.clone(), format!("{list}\nwiki > mail\n"), "wiki > database\n".into(), "srv: wiki\n".into()]
    {
        let mut after = d.clone();
        nexmap_running::typed::enter(&mut after, &text);
        let (was, is) = (d.services.get("wiki").unwrap(), after.services.get("wiki").unwrap());
        assert!(is.needs.contains(&was.needs[0]), "{text}\n{is:?}");
        assert_eq!((&is.priority, &is.start_order), (&was.priority, &was.start_order), "{text}");
        assert!(is.runs_on_named == was.runs_on_named || !is.runs_on.is_empty(), "{text}\n{is:?}");
    }
}
