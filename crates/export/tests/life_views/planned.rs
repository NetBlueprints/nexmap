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
        out.push(format!("Rooms, {mishap:?}: {} {}", said.what, said.then));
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

/// It is said for a design of which nothing of ours is there, and never once one device is.
#[test]
#[ignore = "waits for the rule about a design that is only planned"]
fn it_is_said_that_all_is_planned() {
    let mut dice = Dice(seed());
    for _ in 0..rounds(150) {
        let mut p = with(&random(&mut dice, PLAIN), Status::Planned);
        let ours: Vec<usize> = (0..p.devs.len())
            .filter(|d| p.devs[*d].kind != DeviceType::Isp && !is_cloud(&p.devs[*d]))
            .collect();
        let is_said = |p: &Plan| answers(p).iter().any(|a| a.contains(ALL_PLANNED));
        // The line and the clouds may be there already.
        for d in 0..p.devs.len() {
            if !ours.contains(&d) && dice.one_in(2) {
                p.devs[d].status = Status::Used;
            }
        }
        assert!(ours.is_empty() || is_said(&p), "{}", tell(&p));
        for d in ours {
            p.devs[d].status = Status::Used;
            assert!(!is_said(&p), "{}", tell(&p));
            p.devs[d].status = Status::Planned;
        }
    }
}

/// One device in use and all else planned: what is planned keeps nothing going.
#[test]
fn one_device_in_use_and_the_rest_planned() {
    let (mut dice, mut wrong) = (Dice(seed()), Vec::new());
    for (_, has) in groups() {
        for _ in 0..rounds(10) {
            let mut p = with(&random(&mut dice, Has { status: false, ..has }), Status::Planned);
            let ours = |d: &usize| p.devs[*d].kind != DeviceType::Isp && !is_cloud(&p.devs[*d]);
            let ours: Vec<usize> = (0..p.devs.len()).filter(ours).collect();
            if ours.is_empty() {
                continue;
            }
            let one = dice.pick(&ours);
            p.devs[one].status = Status::Used;
            let design = Design::new(&document(&p));
            for b in questions(&p, &mut Dice(5)) {
                let Some(said) = app(&p, &design, &b) else { continue };
                let found = against(&p, &b, &said, &truth(&p, &b));
                wrong.extend(found.into_iter().map(|f| format!("{f:?} with {:?}: {}", keys(&b), tell(&p))));
            }
        }
    }
    wrong.sort_by_key(String::len);
    assert!(wrong.is_empty(), "{} differ, {}", wrong.len(), wrong[0]);
}
