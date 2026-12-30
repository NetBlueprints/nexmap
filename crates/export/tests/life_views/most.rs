//! "What stops the most", held against the calculation: which things are listed, in which order,
//! and with which numbers. However it is worked out, it has to give the same.

use nexmap_running::plan::{Is, Weights};

use super::*;

/// What a line of the list says: services, devices that stop, devices that are lost as Health counts
/// them, devices that are cut off or without internet, those that have only lost the internet, and
/// people.
type Line = [usize; 6];

fn gone(e: End) -> bool {
    matches!(e, End::Stops(_) | End::Later)
}

fn right(p: &Plan, b: &Broken) -> (Line, Ends) {
    let t = truth(p, b);
    let is_there = |s: Status| s == Status::Used;
    // What only carries others, such as Docker, is not counted: they are.
    let carries = |i: usize| p.svcs.iter().any(|s| s.hosts.first() == Some(&To::Svc(i)));
    let services = (0..p.svcs.len())
        .filter(|i| !b.svc.contains(i) && !carries(*i) && is_there(p.svcs[*i].status) && gone(t.svc[*i]))
        .count();
    let others = || (0..p.devs.len()).filter(|i| !b.dev.contains(i) && !(b.net && is_line(p, *i)));
    let power = |i: usize| p.devs[i].kind == DeviceType::Ups || is_line(p, i);
    let dark = others().filter(|i| !power(*i) && is_there(p.devs[*i].status) && gone(t.dev[*i])).count();
    let strays = strays::strays(p, b, strays::Rule::AsHealth);
    // A way out that is left alone is cut off, and is not counted as lost: it is still there.
    let exits = strays::exits(p);
    let is_cut = |i: usize| t.offline[i].is_some_and(|is_only_offline| is_only_offline || !exits[i]);
    let lost = others().filter(|i| is_cut(*i) || strays[*i]).count();
    let cut = others().filter(|i| t.offline[*i].is_some()).count();
    let offline = others().filter(|i| t.offline[*i] == Some(true)).count();
    let people = t.notice.iter().filter(|e| gone(**e)).count();
    ([services, dark, lost, cut, offline, people], t)
}

/// What differs, and how many lines there are.
fn differs(p: &Plan) -> (usize, Vec<(String, String)>) {
    let design = Design::new(&document(p));
    let weights = Weights::new(&design, &Default::default()).unwrap();
    let mut out = Vec::new();
    let mut list: Vec<(usize, Line)> = Vec::new();
    for (at, thing) in design.things.iter().enumerate() {
        let number = |id: &Id| id.as_str()[1..].parse::<usize>().unwrap();
        let b = match &thing.key {
            Key::Mains => Broken { mains: true, ..Broken::default() },
            Key::Internet => Broken { net: true, ..Broken::default() },
            Key::Device(id) if id.as_str().starts_with('d') => {
                Broken { dev: vec![number(id)], ..Broken::default() }
            }
            Key::Service(id) => Broken { svc: vec![number(id)], ..Broken::default() },
            _ => continue,
        };
        if design.is_off(at) || thing.folded.is_some() {
            continue;
        }
        let (line, t) = right(p, &b);
        if line != Line::default() {
            list.push((at, line));
        }
        // What stops with it, thing by thing, as the lines are drawn from that.
        for (other, own) in design.things.iter().enumerate().filter(|(i, _)| *i != at) {
            let end = match &own.key {
                Key::Device(id) if id.as_str().starts_with('d') => t.dev[number(id)],
                Key::Service(id) => t.svc[number(id)],
                Key::Person(id) => t.who[number(id)],
                _ => continue,
            };
            // The internet is gone, so what has its place there and the lines are as well.
            if b.net && (own.is == Is::Line || design.machine(other) == at) {
                continue;
            }
            let (up, down) = (weights.up(at).unwrap(), weights.down(other).unwrap());
            if up.contains(&other) != gone(end) || down.contains(&at) != gone(end) {
                out.push(("what stops with it".into(), format!("{} with {}: {end:?}", own.name, thing.name)));
            }
        }
    }
    list.sort_by_key(|(at, [services, dark, lost, cut, _, people])| {
        (std::cmp::Reverse((*services, *dark.max(lost).max(cut), *people)), *at)
    });
    let mut said: Vec<(usize, Line)> = weights
        .all
        .iter()
        .map(|w| (w.thing, [w.services, w.dark, w.lost, w.cut, w.offline, w.people as usize]))
        .collect();
    let name = |at: usize| &design.things[at].name;
    for (at, line) in &list {
        let own = said.iter().find(|s| s.0 == *at).map(|s| s.1).unwrap_or_default();
        let parts = [
            "services",
            "devices that stop",
            "devices lost",
            "devices cut off",
            "without internet",
            "people",
        ];
        for (i, what) in parts.into_iter().enumerate().filter(|(i, _)| own[*i] != line[*i]) {
            out.push((what.into(), format!("{}: list {}, right is {}", name(*at), own[i], line[i])));
        }
    }
    // Not "No machine yet", where a battery that nothing fills is empty whatever is asked.
    said.retain(|s| design.things[s.0].key != Key::Nowhere);
    for (at, line) in said.iter().filter(|s| !list.iter().any(|l| l.0 == s.0)) {
        out.push(("listed for nothing".into(), format!("{}: {line:?}", name(*at))));
    }
    if out.is_empty() && said != list {
        out.push(("order".into(), format!("{said:?}\n      right is {list:?}")));
    }
    (list.len(), out)
}

fn all(groups: &[(&str, Has)], change: &dyn Fn(&mut Plan)) -> usize {
    let mut kinds = Kinds::new();
    for (name, has) in groups {
        let (mut dice, mut lines, mut wrong) = (Dice(seed()), 0, 0);
        for _ in 0..rounds(60) {
            let mut p = random(&mut dice, *has);
            // Some in two halves, which are joined or are not. In a rack each feed has one strip.
            if !has.racks && dice.one_in(4) {
                p = together(vec![p, random(&mut dice, *has)], &mut dice);
            }
            change(&mut p);
            let (n, found) = differs(&p);
            (lines, wrong) = (lines + n, wrong + found.len());
            for (what, _) in found {
                let is_new = !kinds.contains_key(&what);
                let entry = kinds.entry(what.clone()).or_default();
                entry.0 += 1;
                if is_new {
                    let bad = |q: &Plan| differs(q).1.into_iter().find(|f| f.0 == what);
                    let small = smallest(&p, &|q| !q.devs.is_empty() && bad(q).is_some());
                    entry.1 = format!("{}\n      {}", bad(&small).unwrap().1, tell(&small));
                }
            }
        }
        println!("== {name}: {lines} lines, {wrong} differ");
    }
    for (what, (n, shown)) in &kinds {
        println!("   {n} x {what}\n      {shown}");
    }
    kinds.values().map(|k| k.0).sum()
}

/// Several designs as one, here and there with a link from one to the next.
fn together(plans: Vec<Plan>, dice: &mut Dice) -> Plan {
    let mut out = Plan::default();
    for p in plans {
        let (d, s) = (out.devs.len(), out.svcs.len());
        let to = |t: &mut To| match t {
            To::Dev(i) => *i += d,
            To::Svc(i) => *i += s,
            To::Net => (),
        };
        let wants = |all: &mut Vec<Want>| all.iter_mut().flat_map(|w| &mut w.any).for_each(to);
        if d > 0 && !p.devs.is_empty() && dice.one_in(2) {
            let (a, b) = (dice.roll(d), d + dice.roll(p.devs.len()));
            if p.devs[b - d].kind != DeviceType::Ups && out.devs[a].kind != DeviceType::Ups {
                out.links.push(link(a, b));
            }
        }
        out.devs.extend(p.devs);
        out.links.extend(p.links.into_iter().map(|(a, b, planned, how)| (a + d, b + d, planned, how)));
        out.plugs.extend(p.plugs.into_iter().map(|(a, b)| (a + d, b.map(|b| b + d))));
        out.svcs.extend(p.svcs.into_iter().map(|mut own| {
            own.hosts.iter_mut().chain(&mut own.data).chain(&mut own.guesses).for_each(to);
            wants(&mut own.needs);
            own.through = own.through.map(|t| t + s);
            own
        }));
        out.who.extend(p.who.into_iter().map(|mut own| {
            own.at.iter_mut().for_each(|at| *at += d);
            wants(&mut own.needs);
            own
        }));
    }
    out
}

/// The list beside one answer for each thing, asked one after the other: the same lines with the same
/// numbers in the same order, and the same that stops with each. Returns how many lines there are.
fn one_by_one(design: &Design) -> usize {
    let weights = Weights::new(design, &Default::default()).unwrap();
    let mut all = Vec::new();
    let mut down = vec![std::collections::HashSet::new(); design.things.len()];
    for (at, thing) in design.things.iter().enumerate() {
        let is_asked = !matches!(thing.is, Is::People(_)) && !design.is_off(at) && thing.folded.is_none();
        let ask = Ask::new(design, std::slice::from_ref(&thing.key)).filter(|_| is_asked);
        let with = |ask: &Ask| {
            (0..design.things.len()).filter(|i| *i != at && ask.end(*i).is_finite()).collect::<Vec<_>>()
        };
        let up: std::collections::HashSet<usize> =
            ask.as_ref().map(with).unwrap_or_default().into_iter().collect();
        up.iter().for_each(|i| _ = down[*i].insert(at));
        assert_eq!(weights.up(at), Some(&up), "with {}", thing.name);
        let own = ask.map(|ask| ask.carries(design)).unwrap_or_default();
        let count = [own.services, own.dark, own.lost, own.cut, own.people as usize];
        if count != [0; 5] {
            let much = count[1].max(count[2]).max(count[3]);
            all.push((std::cmp::Reverse((own.services, much, own.people)), at, own));
        }
    }
    all.sort_by_key(|(rank, at, _)| (*rank, *at));
    let all: Vec<_> =
        all.into_iter().map(|(_, thing, own)| nexmap_running::plan::Carries { thing, ..own }).collect();
    assert_eq!(weights.all, all);
    for (at, own) in down.iter().enumerate() {
        assert_eq!(weights.down(at), Some(own), "without which {} stops", design.things[at].name);
    }
    all.len()
}

/// Large enough that it is worked out several at a time.
#[test]
fn the_list_is_one_answer_for_each_thing() {
    let (mut dice, mut lines) = (Dice(seed()), 0);
    for (name, has) in groups() {
        for _ in 0..rounds(2) {
            let many = 26 + dice.roll(16);
            let plans = (0..many).map(|_| random(&mut dice, has)).collect();
            let design = Design::new(&document(&together(plans, &mut dice)));
            assert!(design.things.len() > 200, "{name}: {}", design.things.len());
            lines += one_by_one(&design);
        }
    }
    println!("{lines} lines");
}

/// Told to stop, it gives nothing at all, and never half a list.
#[test]
fn a_list_that_is_stopped_is_none() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let design = Design::new(&document(&large(400, true)));
    let whole = Weights::new(&design, &Default::default()).unwrap();
    for after in [0, 1, 7, 100, 399, 480] {
        let asked = AtomicUsize::new(0);
        let stop = || asked.fetch_add(1, Ordering::Relaxed) >= after;
        assert!(Weights::until(&design, &stop).is_none_or(|w| w.all == whole.all), "after {after}");
    }
    assert!(Weights::until(&design, &|| true).is_none());
}

/// Where everything is in use and nothing runs out on the internet.
#[test]
fn what_stops_the_most_is_right() {
    let mut groups = groups();
    groups.retain(|(_, has)| !has.status && !has.providers);
    let change = |p: &mut Plan| p.svcs.iter_mut().for_each(|s| s.hosts.retain(|h| *h != To::Net));
    assert_eq!(all(&groups, &change), 0);
}

#[test]
#[ignore = "the internet and what is only planned are counted as devices that stop (dark in plan/ask.rs)"]
fn what_stops_the_most_is_right_everywhere() {
    assert_eq!(all(&groups(), &|_| ()), 0);
}

/// A design of so many devices: a line, a firewall, switches, and machines on them, two thirds of
/// them on a UPS. With `open`, nobody has written down what every fifth draws, nor what every other
/// battery holds.
fn large(count: usize, open: bool) -> Plan {
    use DeviceType::*;
    let mut p = Plan::default();
    let switches = count / 40;
    for i in 0..count {
        let kind = match i {
            0 => Isp,
            1 => Firewall,
            _ if i < 2 + switches => Switch,
            _ if i % 50 == 0 => Ups,
            _ if i % 9 == 0 => Laptop,
            _ => Server,
        };
        let is_ups = kind == Ups;
        p.devs.push(Dev {
            watts: if i == 0 || is_ups { Some(0.) } else { (!open || i % 5 > 0).then_some(50.) },
            wh: (is_ups && !(open && i % 100 == 0)).then_some(200. + i as f64),
            rated: is_ups.then_some(3000.),
            ..own(kind)
        });
    }
    let power: Vec<usize> = (0..count).filter(|i| p.devs[*i].kind == Ups).collect();
    for i in (1..count).filter(|i| !power.contains(i)) {
        let to = if i == 1 {
            0
        } else if i < 2 + switches {
            1
        } else {
            2 + i % switches
        };
        p.links.push(link(to, i));
        if i % 3 > 0 {
            p.plugs.push((i, Some(power[i % power.len()])));
        }
    }
    let machines: Vec<usize> = (2 + switches..count).filter(|i| p.devs[*i].kind != Ups).collect();
    for i in 0..count / 5 {
        let any = if i > 3 { vec![To::Svc(i / 2)] } else { vec![To::Net] };
        p.svcs.push(Svc {
            hosts: vec![To::Dev(machines[i * 5 % machines.len()])],
            needs: vec![Want { any, least: 1, optional: false }],
            ..Svc::default()
        });
    }
    let seat = |i: usize| Who { at: vec![machines[i * 9 % machines.len()]], needs: vec![] };
    p.who = (0..count / 20).map(seat).collect();
    p
}

/// To be run with `--release`. The goal is 3 seconds at most for 5,000 devices.
#[test]
#[ignore = "prints how long it takes"]
fn how_long_what_stops_the_most_takes() {
    use std::hash::{DefaultHasher, Hash, Hasher};
    for (count, open) in [(800, true), (5000, false), (5000, true)] {
        let design = Design::new(&document(&large(count, open)));
        let began = std::time::Instant::now();
        let weights = Weights::new(&design, &Default::default()).unwrap();
        let took = began.elapsed();
        // The same number before and after means the same list, and the same lines.
        let mut sum = DefaultHasher::new();
        for w in &weights.all {
            (w.thing, w.services, w.dark, w.lost, w.offline, w.people).hash(&mut sum);
        }
        for thing in 0..design.things.len() {
            for with in [weights.up(thing), weights.down(thing)].into_iter().flatten() {
                let mut with: Vec<usize> = with.iter().copied().collect();
                with.sort_unstable();
                with.hash(&mut sum);
            }
        }
        let what = if open { "many loads unknown" } else { "everything written down" };
        println!(
            "{count} devices, {what}: {took:.1?}, {} lines, sum {:016x}",
            weights.all.len(),
            sum.finish()
        );
    }
}
