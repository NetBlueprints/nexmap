//! A design of which nothing is there yet: the answers are those of the finished job.

use nexmap_export::onesheet::{
    read::Facts,
    stops::{Stops, Tolls},
};
use nexmap_running::{
    net::{Kind, Net},
    plan::{Is, advice},
    tale::{Mishap, Tale, words},
};

use super::*;

const ALL_PLANNED: &str = "Everything here is planned. This is how it will be once it is built.";

/// Every sentence that the Plan has for a question.
pub fn all_said(design: &Design, ask: &Ask) -> String {
    let mut out = vec![ask.sentence(design)];
    out.extend(ask.notes(design));
    out.extend(
        [
            ask.timing(design),
            ask.open_words(design),
            ask.off_already(design),
            ask.circle_words(design),
            advice(design, ask),
            ask.falls.words(),
            ask.falls.detail(|n| design.net.nodes[n].name.clone()),
        ]
        .into_iter()
        .flatten(),
    );
    out.join(" ")
}

/// Every answer about a design in words and numbers, a line for each.
pub fn answers(p: &Plan) -> Vec<String> {
    let doc = document(p);
    let (design, net, facts) = (Design::new(&doc), Net::new(&doc), Facts::read(&doc));
    let mut out = Vec::new();
    for (i, thing) in design.things.iter().enumerate() {
        out.push(format!("{} is off: {:?}", thing.name, design.off_words(i)));
        if matches!(thing.is, Is::Power(Some(_))) {
            out.push(format!("{}: {:?}", thing.name, design.battery_words(i)));
        }
    }
    out.extend(design.without_power());
    for b in questions(p, &mut Dice(5)) {
        let keys = keys(&b);
        let Some(ask) = Ask::new(&design, &keys) else { continue };
        let ends: Vec<_> = (0..design.things.len()).map(|i| (ask.end(i), ask.is_open(i))).collect();
        out.push(format!("{keys:?}: {} {:?} {ends:?}", all_said(&design, &ask), ask.carries(&design)));
        out.extend(
            Stops::new(&facts, &keys).map(|s| format!("{keys:?} on the Sheet: {:?}", s.words(&facts))),
        );
    }
    let calm = Tale::calm(&net);
    let gear = |n: &usize| matches!(net.nodes[*n].kind, Kind::Gear { .. } | Kind::Ups { .. });
    let each = (0..net.nodes.len()).filter(gear).map(Mishap::Coffee);
    for mishap in each.chain([Mishap::Outage]) {
        let said = words(&net, &Tale::happen(&net, mishap, 0., &calm), 1.);
        // Rooms names two UPS that give out at once in no fixed order.
        let what = format!("{} {}", said.what, said.then).to_lowercase();
        let mut what: Vec<_> = what.split(". ").map(|s| s.trim_end_matches('.')).collect();
        what.sort_unstable();
        out.push(format!("Rooms, {mishap:?}: {what:?}"));
    }
    let tolls = Tolls::new(&facts);
    out.extend(
        tolls.all.iter().map(|t| format!("the list: {} {}", design.things[t.thing].name, t.count_words())),
    );
    out
}

fn with(p: &Plan, status: Status) -> Plan {
    let mut p = p.clone();
    p.devs.iter_mut().for_each(|d| d.status = status);
    p.svcs.iter_mut().for_each(|s| s.status = status);
    p
}

/// What is said of a design that is only planned and not of the same in use, or the other way round.
fn differ(p: &Plan) -> Option<(String, String)> {
    if !is_all_planned(&with(p, Status::Planned)) {
        return None;
    }
    let clean = |p: &Plan| -> Vec<String> {
        let all = answers(p).into_iter().map(|a| a.replace(ALL_PLANNED, ""));
        all.map(|a| a.split_whitespace().collect::<Vec<_>>().join(" ")).collect()
    };
    let (planned, used) = (clean(&with(p, Status::Planned)), clean(&with(p, Status::Used)));
    let other = planned.iter().zip(&used).find(|(a, b)| a != b);
    let length = (planned.len() != used.len()).then(|| ("a line more".to_owned(), "or less".to_owned()));
    other.map(|(a, b)| (a.clone(), b.clone())).or(length)
}

#[test]
#[ignore = "waits for the rule about a design that is only planned"]
fn all_planned_is_answered_as_all_in_use() {
    let mut wrong = 0;
    for (name, has) in groups() {
        let mut dice = Dice(seed());
        for _ in 0..rounds(12) {
            let p = random(&mut dice, Has { status: false, ..has });
            if differ(&p).is_none() {
                continue;
            }
            wrong += 1;
            if wrong < 4 {
                let small = smallest(&p, &|q| !q.devs.is_empty() && differ(q).is_some());
                println!("{name}: {:#?}\n      {}", differ(&small).unwrap(), tell(&small));
            }
        }
    }
    assert_eq!(wrong, 0);
}

/// The Sheet and the page say it of a design of which nothing of ours is there, and no file does once
/// one device is.
#[test]
#[ignore = "waits for the rule about a design that is only planned"]
fn it_is_said_that_all_is_planned() {
    let (mut dice, mut silent) = (Dice(seed()), std::collections::BTreeSet::new());
    for _ in 0..rounds(10) {
        let mut p = with(&random(&mut dice, PLAIN), Status::Planned);
        // The line and the clouds may be there already.
        for d in &mut p.devs {
            if !is_ours(d) && dice.one_in(2) {
                d.status = Status::Used;
            }
        }
        let ours: Vec<usize> = (0..p.devs.len()).filter(|d| is_ours(&p.devs[*d])).collect();
        if ours.is_empty() {
            continue;
        }
        let said =
            |p: &Plan| times::files(p).into_iter().map(|(name, words)| (name, words.contains(ALL_PLANNED)));
        let answering = |name: &str| matches!(name, "the Sheet" | "the page");
        silent.extend(said(&p).filter(|(name, is_said)| answering(name) && !is_said).map(|f| f.0));
        p.devs[dice.pick(&ours)].status = Status::Used;
        for (name, is_said) in said(&p) {
            assert!(!is_said, "{name}: {}", tell(&p));
        }
    }
    assert!(silent.is_empty(), "nothing about it in {silent:?}");
}

/// Some designs of every group, changed by `make`, against the calculation.
fn against_the_calculation(make: &dyn Fn(&mut Plan, &mut Dice), usual: usize) {
    let (mut dice, mut wrong, mut asked) = (Dice(seed()), Vec::new(), 0);
    for (_, has) in groups() {
        for _ in 0..rounds(usual) {
            let mut p = random(&mut dice, Has { status: false, ..has });
            make(&mut p, &mut dice);
            for b in questions(&p, &mut Dice(5)) {
                asked += 1;
                wrong.extend(
                    super::differ(&p, &b)
                        .into_iter()
                        .map(|f| format!("{f:?} with {:?}: {}", keys(&b), tell(&p))),
                );
            }
        }
    }
    println!("== {asked} questions");
    wrong.sort_by_key(String::len);
    assert!(wrong.is_empty(), "{} differ, {}", wrong.len(), wrong[0]);
}

fn is_ours(d: &Dev) -> bool {
    d.kind != DeviceType::Isp && !is_cloud(d)
}

/// One device in use and all else planned: what is planned keeps nothing going.
#[test]
fn one_device_in_use_and_the_rest_planned() {
    let make = |p: &mut Plan, dice: &mut Dice| {
        *p = with(p, Status::Planned);
        let ours: Vec<usize> = (0..p.devs.len()).filter(|d| is_ours(&p.devs[*d])).collect();
        if !ours.is_empty() {
            p.devs[dice.pick(&ours)].status = Status::Used;
        }
    };
    against_the_calculation(&make, 10);
}

/// Nothing in use, some of it out of use, and the services and the lines in any state: what is
/// planned counts as built, and what is out of use does not.
#[test]
#[ignore = "waits for the rule about a design that is only planned"]
fn nothing_in_use_and_some_of_it_out_of_use() {
    let any = [Status::Used, Status::Planned, Status::Out];
    let make = |p: &mut Plan, dice: &mut Dice| {
        for d in &mut p.devs {
            d.status = if is_ours(d) { dice.pick(&any[1..]) } else { dice.pick(&any) };
        }
        p.svcs.iter_mut().for_each(|s| s.status = dice.pick(&any));
    };
    against_the_calculation(&make, 20);
}

/// No device of ours at all: the services say whether it is a plan.
#[test]
#[ignore = "waits for the rule about a design that is only planned"]
fn only_services() {
    let make = |p: &mut Plan, dice: &mut Dice| {
        let lines = 1 + dice.roll(2);
        p.devs = (0..lines)
            .map(|_| own(dice.pick(&[DeviceType::Isp, DeviceType::Cloud, DeviceType::ManagedDb])))
            .collect();
        (p.links, p.plugs) = (Vec::new(), Vec::new());
        let is_there = |t: &To| !matches!(t, To::Dev(d) if *d >= lines);
        for s in &mut p.svcs {
            s.status =
                dice.pick(&[Status::Planned, Status::Planned, Status::Planned, Status::Out, Status::Used]);
            s.hosts.retain(is_there);
            s.data.retain(is_there);
            s.guesses.retain(is_there);
            s.needs.iter_mut().for_each(|n| n.any.retain(is_there));
        }
        for w in &mut p.who {
            w.at.retain(|d| *d < lines);
            w.needs.iter_mut().for_each(|n| n.any.retain(is_there));
        }
    };
    against_the_calculation(&make, 40);
}
