//! Health, the stress test and the Plan beside each other, with what stands at a provider.

use nexmap_plan::blast::{StressTest, Target};

use super::*;

type Found = Vec<(&'static str, String)>;

/// Only the drawing: no power, no cables, no services, everything in use. An access point has its
/// power from the switch, so nothing has that either.
pub fn drawing(p: &Plan) -> Plan {
    let keep: Vec<usize> = (0..p.devs.len()).filter(|d| p.devs[*d].kind != DeviceType::Ups).collect();
    let to = |d: usize| keep.iter().position(|k| *k == d);
    let mut links: Vec<_> = p
        .links
        .iter()
        .filter_map(|l| Some((to(l.0)?, to(l.1)?, false, if l.3 == How::Vpn { l.3 } else { How::Link })))
        .collect();
    links.sort_by_key(|l| (l.0, l.1));
    links.dedup_by_key(|l| (l.0.min(l.1), l.0.max(l.1)));
    Plan { devs: keep.iter().map(|d| own(p.devs[*d].kind.clone())).collect(), links, ..Plan::default() }
}

pub fn differ(p: &Plan) -> Found {
    let doc = document(p);
    let design = Design::new(&doc);
    let test = StressTest::new(&doc);
    let points = nexmap_engine::health::single_points(&doc);
    let mut out = Vec::new();
    for (d, dev) in p.devs.iter().enumerate() {
        let gone = id('d', d);
        let blast = test.fail([&gone], &Target::AnyExit);
        let health = points.iter().find(|s| s.device == gone).map_or(0, |s| s.isolates);
        if !nexmap_engine::health::is_outside(&dev.kind) && health != blast.isolated.len() {
            out.push(("Health and the stress test", format!("d{d}: {health} and {}", blast.isolated.len())));
        }
        if blast.isolated.iter().any(|i| (0..p.devs.len()).any(|o| *i == id('d', o) && is_cloud(&p.devs[o])))
        {
            out.push(("the stress test isolates what is at a provider", format!("d{d}")));
        }
        let Some(ask) = Ask::new(&design, &[Key::Device(gone.clone())]) else { continue };
        let stops = (0..p.devs.len())
            .any(|o| o != d && design.at(&Key::Device(id('d', o))).is_some_and(|at| ask.end(at) == 0.));
        let lost = ask.carries(&design).lost;
        if !stops && lost != blast.isolated.len() {
            // Left with nobody: cut off for the Plan, and for Health a network of two that is gone.
            let is_alone =
                |o: usize| !p.links.iter().any(|l| (l.0 == o && l.1 != d) || (l.1 == o && l.0 != d));
            let extra: Vec<usize> = (0..p.devs.len())
                .filter(|o| *o != d && !blast.isolated.contains(&id('d', *o)))
                .filter(|o| {
                    design
                        .at(&Key::Device(id('d', *o)))
                        .is_some_and(|at| ask.cut.contains(&at) || ask.strays.contains(&at))
                })
                .collect();
            if lost == blast.isolated.len() + extra.len() && extra.iter().all(|o| is_alone(*o)) {
                continue;
            }
            // What stands at a provider beside the line has the internet by itself for the Plan, and
            // an internet gateway beside a line is a way out for the stress test alone.
            let is_theirs = |o: usize| is_cloud(&p.devs[o]);
            let is_beside = p
                .links
                .iter()
                .any(|l| (is_line(p, l.0) && is_theirs(l.1)) || (is_line(p, l.1) && is_theirs(l.0)));
            let has_line = (0..p.devs.len()).any(|o| is_line(p, o));
            if is_beside || has_line && p.devs.iter().any(|o| o.kind == DeviceType::InternetGateway) {
                continue;
            }
            let how = if lost > blast.isolated.len() {
                "the Plan counts more than the stress test"
            } else {
                "the Plan counts less than the stress test"
            };
            out.push((how, format!("d{d}: {lost} and {}: {}", blast.isolated.len(), ask.sentence(&design))));
        }
    }
    out
}

fn told_of_power(p: &Plan) -> Found {
    let design = Design::new(&document(p));
    let p = &as_built(p);
    let at = |design: &Design, d: usize| design.at(&Key::Device(id('d', d)));
    let mut out = Vec::new();
    for (d, dev) in p.devs.iter().enumerate() {
        let Some(own) = at(&design, d) else { continue };
        if dev.kind == DeviceType::Ups {
            let on: Vec<usize> = p.plugs.iter().filter(|l| l.1 == Some(d) && l.0 != d).map(|l| l.0).collect();
            let carried = design.things.iter().filter(|t| t.feeds.contains(&own)).count();
            let words = design.battery_words(own).0;
            if !dev.strip && !on.is_empty() && words == "Nothing is plugged into it" {
                out.push(("nothing is plugged in, and something is", format!("d{d}: {on:?}")));
            }
            if !dev.strip && words == "Nothing is plugged into it" && carried > 0 {
                out.push(("nothing is plugged in, and it gives power to", format!("d{d}: {carried}")));
            }
            if !dev.strip && carried == 0 && words != "Nothing is plugged into it" {
                out.push((
                    "it carries something, and the panel says nothing is plugged into it yet",
                    format!("d{d}: {words}"),
                ));
            }
            if !dev.strip && !on.is_empty() && carried == 0 {
                out.push(("the panel says nothing is plugged into it yet", format!("d{d}: {on:?} {words}")));
            }
        }
        let Some(why) = design.off_words(own) else { continue };
        if dev.status != Status::Used {
            continue;
        }
        let named =
            why.strip_prefix("It is off, because d").and_then(|w| w.split(' ').next()?.parse::<usize>().ok());
        // Or no outlet is left.
        let Some(n) = named else { continue };
        let state = match p.devs[n].status {
            Status::Used => "has no power",
            Status::Planned => "is only planned",
            Status::Out => "is out of use",
        };
        if !why.contains(state) {
            out.push(("not its state", format!("d{d}: {why}")))
        }
    }
    out
}

pub fn all_kinds(
    groups: &[(&str, Has)],
    usual: usize,
    plans: &mut dyn FnMut(&mut Dice, Has) -> Plan,
    differ: &dyn Fn(&Plan) -> Found,
) -> usize {
    let mut kinds = Kinds::new();
    let mut asked = 0;
    for (_, has) in groups {
        let mut dice = Dice(seed());
        for _ in 0..rounds(usual) {
            let p = plans(&mut dice, *has);
            asked += p.devs.len();
            for (what, _) in differ(&p) {
                let is_new = !kinds.contains_key(what);
                let own = kinds.entry(what.into()).or_default();
                own.0 += 1;
                if is_new {
                    let bad = |q: &Plan| differ(q).into_iter().find(|f| f.0 == what);
                    let small = smallest(&p, &|q| !q.devs.is_empty() && bad(q).is_some());
                    own.1 = format!("{}\n      {}", bad(&small).unwrap().1, tell(&small));
                }
            }
        }
    }
    println!("== {asked} devices, {} kinds differ", kinds.len());
    for (what, (n, shown)) in &kinds {
        println!("   {n} x {what}\n      {shown}");
    }
    kinds.len()
}

#[test]
fn health_the_stress_test_and_the_plan() {
    assert_eq!(all_kinds(&groups(), 60, &mut |dice, has| drawing(&random(dice, has)), &differ), 0);
}

/// What stands at a provider and loses its path too is said beside the number, in the stress test and in
/// Health, and is counted here by walking the drawing.
fn at_a_provider_too(p: &Plan) -> Found {
    // Without a way out it goes by the larger part.
    if !strays::exits(p).contains(&true) {
        return Found::new();
    }
    let doc = document(p);
    let (test, health) = (StressTest::new(&doc), nexmap_engine::analyze_health(&doc));
    let mut out = Vec::new();
    for d in 0..p.devs.len() {
        let gone = id('d', d);
        let blast = test.fail([&gone], &Target::AnyExit);
        let exits: Vec<usize> =
            (0..p.devs.len()).filter(|e| blast.destinations.contains(&id('d', *e))).collect();
        let reached = |without: Option<usize>| {
            let mut seen: Vec<bool> =
                (0..p.devs.len()).map(|i| exits.contains(&i) && Some(i) != without).collect();
            for _ in 0..p.devs.len() {
                for (a, b, ..) in &p.links {
                    if Some(*a) != without && Some(*b) != without {
                        (seen[*a], seen[*b]) = (seen[*a] || seen[*b], seen[*a] || seen[*b]);
                    }
                }
            }
            seen
        };
        let (before, after) = (reached(None), reached(Some(d)));
        let lost = |theirs: bool| {
            let is_lost = |i: &usize| *i != d && before[*i] && !after[*i];
            (0..p.devs.len()).filter(is_lost).filter(|i| is_cloud(&p.devs[*i]) == theirs).count()
        };
        let (ours, theirs) = (lost(false), lost(true));
        let more = match theirs {
            0 => String::new(),
            1 => " 1 more at a provider is not counted.".into(),
            n => format!(" {n} more at a provider are not counted."),
        };
        let said = blast.verdict(&doc).sentence;
        let is_right = match (ours, theirs) {
            _ if exits == [d] => said.starts_with("Every exit is down") && said.contains(&more),
            (0, 0) => said.starts_with("Holding"),
            (0, n) => {
                said.starts_with("No device of yours") && said.contains(&format!("{n} at a provider did"))
            }
            _ => said.contains(" isolated") && said.contains(&more),
        };
        if !is_right || theirs == 0 && said.contains("at a provider") {
            out.push(("the stress test about a provider", format!("d{d}, {ours} and {theirs}: {said}")));
        }
        let name = format!("d{d} is a single point of failure.");
        let Some(issue) = health.issues.iter().find(|i| i.message.starts_with(&name)) else { continue };
        if issue.message.contains("at a provider") != (theirs > 0) || !issue.message.ends_with(&more) {
            out.push(("Health about a provider", format!("d{d}, {ours} and {theirs}: {}", issue.message)));
        }
    }
    out
}

#[test]
fn what_a_provider_has_is_said_beside_the_number() {
    let mut plans = |dice: &mut Dice, has| drawing(&random(dice, has));
    assert_eq!(all_kinds(&groups(), 60, &mut plans, &at_a_provider_too), 0);
}

#[test]
fn why_it_is_off_and_what_is_plugged_in() {
    let mut plans = |dice: &mut Dice, has| {
        let mut p = random(dice, has);
        for d in &mut p.devs {
            if dice.one_in(5) {
                d.status = dice.pick(&[Status::Planned, Status::Out]);
            }
        }
        p
    };
    assert_eq!(all_kinds(&groups(), 60, &mut plans, &told_of_power), 0);
}

/// How many devices a sentence says are cut off, without internet, or without the rest, all together.
fn number_in(said: &str) -> usize {
    let verbs = [" cut off", " without internet", " lose", " no longer reach"];
    let clauses = said.split([',', '.']).filter(|c| verbs.iter().any(|v| c.contains(v)));
    let number = |word: &str| match word {
        "one" | "One" => Some(1),
        word => word.parse::<usize>().ok(),
    };
    clauses.filter_map(|c| c.split(' ').find_map(number)).sum()
}

/// The numbers in the sentence beside the list, the lone ways out left out of both.
fn sentence_and_list(p: &Plan) -> Found {
    let design = Design::new(&document(p));
    let p = &as_built(p);
    let mut out = Found::new();
    for b in questions(p, &mut Dice(5)) {
        let Some(ask) = Ask::new(&design, &keys(&b)) else { continue };
        let (said, lost) = (ask.sentence(&design), ask.carries(&design).lost);
        // Where it falls into parts, the sentence has their sizes instead.
        if !said.contains(" parts ") && number_in(&said) != lost {
            out.push(("the sentence and the number beside it", format!("{:?}: {lost}: {said}", keys(&b))));
        }
        let lone = exits_alone(p, &ask, &design);
        if let Some(d) = lone {
            out.push(("a lone way out is counted", format!("d{d} with {:?}: {said}", keys(&b))));
        }
    }
    out
}

/// A way out that is counted as cut off, where no line is drawn and nobody is with it.
fn exits_alone(p: &Plan, ask: &Ask, design: &Design) -> Option<usize> {
    let exits = strays::exits(p);
    let has_line = (0..p.devs.len()).any(|d| is_line(p, d));
    (0..p.devs.len())
        .filter(|d| !has_line && exits[*d])
        .find(|d| design.at(&Key::Device(id('d', *d))).is_some_and(|at| ask.cut.contains(&at)))
}

#[test]
fn the_numbers_in_the_sentence() {
    let mut plans = |dice: &mut Dice, has| {
        let mut p = drawing(&random(dice, has));
        for d in &mut p.devs {
            if dice.one_in(9) {
                d.status = dice.pick(&[Status::Planned, Status::Out]);
            }
        }
        p
    };
    assert_eq!(all_kinds(&groups(), 60, &mut plans, &sentence_and_list), 0);
}
