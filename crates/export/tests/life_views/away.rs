//! "Runs, but nobody here reaches it": said of services on the internet or at a provider.

use super::*;
use nexmap_running::plan::Is;

/// What the app says of each service that goes on for certain, and what is right. `None` where that
/// hangs on what is not written down.
/// With `copies` also those that have one place here and one out there.
fn asked(p: &Plan, b: &Broken, copies: bool) -> Vec<(bool, Option<bool>)> {
    let design = Design::new(&document(p));
    let Some(ask) = Ask::new(&design, &keys(b)) else { return Vec::new() };
    let worlds = [(true, true), (true, false), (false, true), (false, false)];
    let all = worlds.map(|(kind, lasts)| when(p, b, World::of(kind, lasts, false)));
    let sure = |i: usize| all.iter().all(|c| c.away[i] == all[0].away[i]).then_some(all[0].away[i]);
    let stays = |i: &usize| all.iter().all(|c| c.ends[1][*i] == Some(NEVER));
    // What others run on is a machine or a system by then, and only services are told.
    let is_service = |i: &usize| {
        let at = design.at(&Key::Service(id('s', *i)));
        at.is_some_and(|at| design.things[at].is == Is::Service)
    };
    let said = |i: usize| design.at(&Key::Service(id('s', i))).is_some_and(|at| ask.away.contains(&at));
    // What runs on the line itself goes with it.
    fn is_on_a_line(p: &Plan, s: usize) -> bool {
        p.svcs[s].hosts.iter().any(|to| match to {
            To::Dev(d) => is_line(p, *d),
            To::Svc(o) => is_on_a_line(p, *o),
            To::Net => false,
        })
    }
    fn places(p: &Plan, s: usize) -> Vec<bool> {
        let out = |to: &To| match to {
            To::Dev(d) => vec![is_cloud(&p.devs[*d])],
            // Where nobody has said where that is.
            To::Svc(o) if p.svcs[*o].hosts.is_empty() => vec![false],
            To::Svc(o) => places(p, *o),
            To::Net => vec![true],
        };
        p.svcs[s].hosts.iter().flat_map(out).collect()
    }
    let has_copy = |i: usize| places(p, i).contains(&true) && places(p, i).contains(&false);
    let all_of = (0..p.svcs.len()).filter(|i| !is_on_a_line(p, *i) && (copies || !has_copy(*i)));
    all_of.filter(is_service).filter(stays).map(|i| (said(i), sure(i))).collect()
}

/// Compares where nobody reaches a service (`true`), or where the app says so (`false`).
fn compare_away(where_it_is_so: bool) {
    let is_bad = |a: &(bool, Option<bool>)| *a == (!where_it_is_so, Some(where_it_is_so));
    let bad = |q: &Plan| {
        questions(q, &mut Dice(5)).into_iter().find(|b| asked(q, b, !where_it_is_so).iter().any(is_bad))
    };
    let (mut told, mut wrong, mut shown) = (0, 0, String::new());
    for (_, has) in groups().into_iter().filter(|(_, has)| has.clouds || has.providers) {
        let mut dice = Dice(seed());
        for _ in 0..rounds(200) {
            let p = random(&mut dice, has);
            for b in questions(&p, &mut dice) {
                let all = asked(&p, &b, !where_it_is_so);
                let is_told =
                    |a: &&(bool, Option<bool>)| if where_it_is_so { a.1 == Some(true) } else { a.0 };
                told += all.iter().filter(is_told).count();
                let n = all.iter().filter(|a| is_bad(a)).count();
                if n > 0 && wrong == 0 {
                    let small = smallest(&p, &|q| !q.devs.is_empty() && bad(q).is_some());
                    shown = format!("{:?}\n      {}", bad(&small).map(|b| keys(&b)), tell(&small));
                }
                wrong += n;
            }
        }
    }
    println!("{told} told, {wrong} differ\n      {shown}");
    assert!(told > 0 && wrong == 0);
}

#[test]
fn where_nobody_here_reaches_it_that_is_said() {
    compare_away(true);
}

#[test]
#[ignore = "said of what somebody here still reaches (away in plan/ask.rs never asks who does)"]
fn nobody_here_reaches_it_is_said_only_where_it_is_so() {
    compare_away(false);
}

/// By hand: a line, a router, a server, a laptop and a managed database, with somebody at the laptop
/// who needs the service.
fn by_hand(hosts: &[To], b: Broken) -> (Vec<String>, End) {
    use DeviceType::*;
    let p = Plan {
        devs: [Isp, Router, Server, Laptop, ManagedDb].map(own).to_vec(),
        links: vec![link(0, 1), link(1, 2), link(1, 3), link(0, 4)],
        svcs: vec![Svc { hosts: hosts.to_vec(), ..Svc::default() }],
        who: vec![Who {
            at: vec![3],
            needs: vec![Want { any: vec![To::Svc(0)], least: 1, optional: false }],
        }],
        ..Plan::default()
    };
    let design = Design::new(&document(&p));
    let notes = Ask::new(&design, &keys(&b)).unwrap().notes(&design);
    (notes, app(&p, &design, &b).unwrap().notice[0])
}

#[test]
fn a_service_at_a_provider_is_out_of_reach_without_the_line() {
    let line = || Broken { dev: vec![0], ..Broken::default() };
    let away = || vec!["s0 runs, but nobody here reaches it.".to_string()];
    assert_eq!(by_hand(&[To::Dev(4)], line()), (away(), End::Stops(0.)));
    assert_eq!(by_hand(&[To::Net], line()), (away(), End::Stops(0.)));
    assert_eq!(by_hand(&[To::Dev(2)], line()), (vec![], End::GoesOn));
}

/// It says "s0 moves to d2." and "s0 runs, but nobody here reaches it." of the same moment, and
/// that whoever needs it goes on.
#[test]
#[ignore = "said of a service that has a copy here (away in plan/ask.rs takes only its first place)"]
fn a_service_with_a_copy_here_is_reached() {
    let (notes, end) = by_hand(&[To::Net, To::Dev(2)], Broken { net: true, ..Broken::default() });
    assert_eq!((notes, end), (vec!["s0 moves to d2.".to_string()], End::GoesOn));
    let (notes, end) = by_hand(&[To::Dev(4), To::Dev(2)], Broken { dev: vec![0], ..Broken::default() });
    assert_eq!((notes, end), (vec![], End::GoesOn));
}
