//! Rooms beside the Plan: the same word for the same device, and the same people.

use nexmap_running::{
    lasts::SOMETIME,
    net::{Doubt, Kind, Net},
    tale::{MINUTE, Mishap, Tale},
};

use super::*;

/// What a view says of one device or person that goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Word {
    Nothing,
    Offline,
    CutOff,
    /// Cut off or not: that is not known.
    Perhaps,
    Notices,
    Stops,
}

fn in_rooms(net: &Net, tale: &Tale, node: usize) -> Word {
    let is_person = matches!(net.nodes[node].kind, Kind::Person(_));
    match node {
        n if !tale.state.up[n] && net.rest.up[n] => Word::Stops,
        n if tale.cut.contains(&n) => Word::CutOff,
        n if tale.offline.contains(&n) => Word::Offline,
        n if tale.cut_people.contains(&n) => Word::Notices,
        // What may have stopped is told as that.
        n if tale.perhaps.contains(&n) && !is_person => Word::Perhaps,
        _ => Word::Nothing,
    }
}

/// The same from the Plan, for the first moment.
fn in_the_plan(ask: &Ask, thing: usize) -> Word {
    match thing {
        t if ask.end(t) == 0. => Word::Stops,
        t if ask.cut.contains(&t) => Word::CutOff,
        t if ask.offline.contains(&t) => Word::Offline,
        t if ask.cut_at(t) == Some(0.) => Word::Notices,
        _ => Word::Nothing,
    }
}

type Found = Vec<(String, String)>;

/// Everything that can happen in both views, and where they differ.
fn beside(p: &Plan) -> (usize, Found) {
    let doc = document(p);
    let (design, net) = (Design::new(&doc), Net::new(&doc));
    assert_eq!(net.nodes.len(), design.net.nodes.len());
    let calm = Tale::calm(&net);
    let mut ways = vec![(Mishap::Outage, vec![Key::Mains])];
    let mut lines = Vec::new();
    for (i, node) in net.nodes.iter().enumerate() {
        if let Some(own) = node.device.clone().filter(|_| net.rest.up[i]) {
            ways.push((Mishap::Coffee(i), vec![Key::Device(own.clone())]));
            lines.extend((node.kind == Kind::Line).then_some(own));
        }
    }
    let first = net.nodes.iter().find(|n| n.kind == Kind::Line).and_then(|n| n.device.clone());
    ways.extend(
        first.filter(|l| lines.contains(l)).map(|l| (Mishap::Storm, vec![Key::Mains, Key::Device(l)])),
    );
    let (mut told, mut out) = (0, Found::new());
    for (mishap, keys) in ways {
        let Some(ask) = Ask::new(&design, &keys) else { continue };
        let mut tale = Tale::happen(&net, mishap, 0., &calm);
        let is_told = |node: usize| {
            let thing = design.thing_of(node).filter(|t| !ask.is_broken(*t))?;
            let kind = &net.nodes[node].kind;
            // What is only planned is no device yet, and is not told of.
            let is_told = matches!(kind, Kind::Gear { .. } | Kind::Person(_)) && !design.is_planned(thing);
            is_told.then_some(thing)
        };
        let name = |node: usize| &net.nodes[node].name;
        for node in 0..net.nodes.len() {
            let Some(thing) = is_told(node) else { continue };
            told += 1;
            let (rooms, plan) = (in_rooms(&net, &tale, node), in_the_plan(&ask, thing));
            // Rooms does not look ahead. What it is not sure of now, the Plan is not either, or it
            // happens later for certain.
            let later = ask.cut_later.iter().any(|c| c.1 == thing) || ask.end(thing).is_finite();
            let is_fine = match (rooms, plan) {
                (Word::Perhaps, _) => plan == Word::Nothing && (ask.is_open(thing) || later),
                // It may stop at once or later, or give out only if a load is too much: Rooms goes
                // on as if it held, and says that it may not.
                (Word::Nothing, Word::Stops) => tale.open.contains(&node),
                (a, b) => a == b || a == Word::Nothing && tale.open.contains(&node),
            };
            // With no battery in use there is no later, so the Plan has nothing to be unsure of
            // that Rooms does not know as well. Only what may give out under a load that nobody
            // knows may bring a battery into use.
            let is_silent = rooms == Word::Nothing
                && ask.perhaps.iter().any(|u| u.0 == thing && !matches!(u.1, Doubt::Load(_)))
                && tale.batteries.is_empty()
                && matches!(net.nodes[node].kind, Kind::Gear { .. })
                && !tale.open.contains(&node);
            if !is_fine || is_silent {
                let plan = if is_silent { Word::Perhaps } else { plan };
                out.push((
                    format!("at once: Rooms {rooms:?}, the Plan {plan:?}"),
                    format!("{} with {keys:?}", name(node)),
                ));
            }
        }
        // On through the batteries, where all of them are known, to the end.
        let is_known = ask.at_most.is_none()
            && !ask.ends.contains(&SOMETIME)
            && ask.cut_later.iter().chain(&ask.cut_people).all(|c| c.0 != SOMETIME)
            && ask.unknown.is_empty()
            && ask.perhaps.is_empty();
        if !is_known || tale.batteries.is_empty() {
            continue;
        }
        while let Some(next) = tale
            .batteries
            .iter()
            .filter(|b| b.1.is_finite())
            .map(|(_, whole, from)| from + (whole + 0.05) * MINUTE)
            .reduce(f32::min)
        {
            let Some(more) = tale.runs_out(&net, next) else { break };
            tale = more;
        }
        for node in 0..net.nodes.len() {
            let Some(thing) = is_told(node) else { continue };
            let rooms = in_rooms(&net, &tale, node);
            let is_person = matches!(net.nodes[node].kind, Kind::Person(_));
            let is_gone = matches!(rooms, Word::CutOff | Word::Offline | Word::Notices);
            let is_lost = [&ask.cut, &ask.offline].iter().any(|c| c.contains(&thing))
                || ask.cut_later.iter().any(|c| c.1 == thing)
                || is_person && ask.cut_at(thing).is_some();
            let stops = ask.end(thing).is_finite();
            if (rooms == Word::Stops) != stops || !stops && is_gone != is_lost {
                out.push((
                    format!("in the end: Rooms {rooms:?}, the Plan stops {stops}, cut off {is_lost}"),
                    format!("{} with {keys:?}", name(node)),
                ));
            }
        }
    }
    (told, out)
}

/// How many were told, and each kind of difference with its smallest design.
fn all(groups: &[(&str, Has)]) -> usize {
    let mut kinds: Kinds = Kinds::new();
    for (name, has) in groups {
        let (mut dice, mut told, mut wrong) = (Dice(seed()), 0, 0);
        for _ in 0..rounds(100) {
            let p = random(&mut dice, *has);
            let (n, found) = beside(&p);
            (told, wrong) = (told + n, wrong + found.len());
            for (what, _) in found {
                let is_new = !kinds.contains_key(&what);
                let entry = kinds.entry(what.clone()).or_default();
                entry.0 += 1;
                if is_new {
                    let bad = |q: &Plan| beside(q).1.into_iter().find(|f| f.0 == what);
                    let small = smallest(&p, &|q| !q.devs.is_empty() && bad(q).is_some());
                    entry.1 = format!("{}\n      {}", bad(&small).unwrap().1, tell(&small));
                }
            }
        }
        println!("== {name}: {told} told, {wrong} differ");
    }
    for (what, (n, shown)) in &kinds {
        println!("   {n} x {what}\n      {shown}");
    }
    kinds.values().map(|k| k.0).sum()
}

/// Where everything is in use, nothing is cabled apart from its link, and nothing may give out under
/// a load that nobody knows.
#[test]
fn rooms_says_what_the_plan_says() {
    let mut groups = groups();
    groups.retain(|(_, has)| !has.status && !has.cables && !(has.ratings && has.unknown_watts));
    assert_eq!(all(&groups), 0);
}

#[test]
fn rooms_says_what_the_plan_says_everywhere() {
    assert_eq!(all(&groups()), 0);
}

/// What is said of the parts at the first moment, where no battery has a say: one sentence in both,
/// with the same reason.
#[test]
fn rooms_says_the_same_of_the_parts() {
    let mut dice = Dice(seed());
    let (mut told, mut open, mut wrong) = (0, 0, Kinds::new());
    let differs = |p: &Plan| {
        let doc = document(p);
        let (design, net) = (Design::new(&doc), Net::new(&doc));
        let calm = Tale::calm(&net);
        let mut out = Vec::new();
        for (i, node) in net.nodes.iter().enumerate().filter(|(i, _)| net.rest.up[*i]) {
            let Some(own) = &node.device else { continue };
            let Some(ask) = Ask::new(&design, &[Key::Device(own.clone())]) else { continue };
            let tale = Tale::happen(&net, Mishap::Coffee(i), 0., &calm);
            if tale.batteries.is_empty() && ask.batteries.is_empty() {
                let (rooms, plan) = (tale.falls.words(), ask.falls.words());
                out.push((rooms.unwrap_or_default(), plan.unwrap_or_default()));
            }
        }
        out
    };
    for (_, has) in groups().into_iter().filter(|(_, has)| !has.status && !has.providers) {
        for _ in 0..rounds(200) {
            let p = random(&mut dice, has);
            let all = differs(&p);
            told += all.iter().filter(|w| !w.1.is_empty()).count();
            open += all.iter().filter(|w| w.1.contains("because")).count();
            for (rooms, plan) in all.into_iter().filter(|w| w.0 != w.1) {
                let reason = |w: &str| w.rsplit("because ").next().unwrap_or_default().to_owned();
                let what = format!("Rooms: {}  The Plan: {}", reason(&rooms), reason(&plan));
                let is_same = |w: &(String, String)| w.0 != w.1 && w.1 == plan;
                let entry = wrong.entry(what).or_default();
                entry.0 += 1;
                if entry.0 == 1 {
                    let small = smallest(&p, &|q| !q.devs.is_empty() && differs(q).iter().any(is_same));
                    entry.1 = tell(&small);
                }
            }
        }
    }
    println!("{told} told, {open} of them open");
    for (what, (n, shown)) in &wrong {
        println!("   {n} x {what}\n      {shown}");
    }
    assert!(wrong.is_empty());
}

/// Rooms beside the calculation itself, as it takes its answer from the engine and both could be
/// wrong together: the first moment in full, and when everything stops by its own countdown.
/// Something may be pulled out while a battery runs, which goes on with what it still holds.
fn beside_the_truth(p: &Plan, dice: &mut Dice) -> (usize, Found) {
    let doc = document(p);
    let net = Net::new(&doc);
    let calm = Tale::calm(&net);
    let dev = |d: usize| net.of(&id('d', d));
    let (mut told, mut out) = (0, Found::new());
    // What can be pulled out: a cord, and a link that gives no power.
    let lead = |of: char, i: usize| {
        let own = Some(id(of, i));
        net.leads.iter().position(|l| own == if of == 'c' { l.supply.clone() } else { l.id.clone() })
    };
    let gives_power = |l: &(usize, usize, bool, How)| {
        let is_fed = |d: usize| matches!(p.devs[d].kind, DeviceType::AccessPoint | DeviceType::Camera);
        l.2 || is_fed(l.0) || is_fed(l.1)
    };
    let mut pulls: Vec<(usize, bool, usize)> = Vec::new();
    pulls.extend((0..p.plugs.len()).filter_map(|i| Some((lead('c', i)?, true, i))));
    let links = p.links.iter().enumerate().filter(|(_, l)| l.3 == How::Link && !gives_power(l));
    pulls.extend(links.filter_map(|(i, _)| Some((lead('l', i)?, false, i))));
    let pull = |b: &Broken, own: (usize, bool, usize)| {
        let mut b = b.clone();
        if own.1 { &mut b.cords } else { &mut b.links }.push(own.2);
        b
    };
    let none = Broken::default();
    let first_line = net.nodes.iter().find(|n| n.kind == Kind::Line).and_then(|n| n.device.clone());
    let first_line = first_line.and_then(|l| l.as_str().get(1..)?.parse::<usize>().ok());
    let mut ways = vec![(Mishap::Outage, Broken { mains: true, ..none.clone() })];
    if let Some(line) = first_line {
        ways.push((Mishap::Digger, Broken { dev: vec![line], ..none.clone() }));
        ways.push((Mishap::Storm, Broken { mains: true, dev: vec![line], ..none.clone() }));
    }
    for d in 0..p.devs.len() {
        let Some(node) = dev(d).filter(|n| net.rest.up[*n]) else { continue };
        let is_strip = net.nodes[node].kind == Kind::Strip;
        let mishap = if is_strip { Mishap::Cat(node) } else { Mishap::Coffee(node) };
        ways.push((mishap, Broken { dev: vec![d], ..none.clone() }));
    }
    ways.extend(pulls.iter().map(|own| (Mishap::Pulled(own.0), pull(&none, *own))));
    for (mishap, b) in ways {
        let mut tale = Tale::happen(&net, mishap, 0., &calm);
        // What is pulled out next, and after how many minutes.
        let next = matches!(mishap, Mishap::Pulled(_)) && dice.one_in(2);
        let next = next.then(|| (0.5 + dice.roll(600) as f64 / 3., pulls[dice.roll(pulls.len())]));
        let next = next.filter(|(_, own)| mishap != Mishap::Pulled(own.0));
        let mut turns = vec![(0., b.clone())];
        turns.extend(next.map(|(at, own)| (at, pull(&b, own))));
        let own = truth(p, &b);
        let mut put = |what: &str, who: String, said: String, right: String| {
            out.push((format!("{what}: Rooms {said}, right is {right}"), format!("{who} with {turns:?}")));
        };
        let word = |e: End| match e {
            End::Stops(t) if t < 0.05 => "stops",
            End::Stops(_) | End::Later | End::GoesOn => "goes on",
            End::NotKnown => "not known",
            End::Off => "off",
        };
        let state = |n: usize| match n {
            n if !net.rest.up[n] => "off",
            n if !tale.state.up[n] => "stops",
            n if tale.open.contains(&n) => "not known",
            _ => "goes on",
        };
        let is_there = |i: &usize| p.devs[*i].status == Status::Used && !b.dev.contains(i);
        let person = |i: usize| net.named(&format!("p{i}"));
        let mut row = |what: &str, i: usize, node: Option<usize>, end: End| {
            let Some(node) = node else { return };
            told += 1;
            if state(node) != word(end) && end != End::Off {
                put(what, format!("{what} {i}"), state(node).into(), word(end).into());
            }
        };
        (0..p.devs.len()).filter(is_there).for_each(|i| row("device", i, dev(i), own.dev[i]));
        let used = |i: &usize| p.svcs[*i].status == Status::Used;
        (0..p.svcs.len())
            .filter(used)
            .for_each(|i| row("service", i, net.of_service(&id('s', i)), own.svc[i]));
        (0..p.who.len()).for_each(|i| row("person", i, person(i), own.who[i]));
        // Cut off, without internet, or not known, for what goes on.
        let exits = strays::exits(p);
        for (i, node) in (0..p.devs.len()).filter(is_there).filter_map(|i| Some((i, dev(i)?))) {
            if p.devs[i].kind == DeviceType::Ups || word(own.dev[i]) != "goes on" {
                continue;
            }
            let right = match (own.offline[i], own.cut[i]) {
                // A way out that is left alone, or may be, is still there, and not cut off.
                _ if exits[i] => Word::Nothing,
                (Some(true), _) => Word::Offline,
                (Some(false), _) => Word::CutOff,
                (_, End::NotKnown) => Word::Perhaps,
                _ => Word::Nothing,
            };
            let said = in_rooms(&net, &tale, node);
            if said != right {
                put("cut off", format!("d{i}"), format!("{said:?}"), format!("{right:?}"));
            }
        }
        for (i, node) in (0..p.who.len()).filter_map(|i| Some((i, person(i)?))) {
            let is_now = |e: End| word(e) == "stops";
            let right = is_now(own.notice[i]) && !is_now(own.who[i]);
            if word(own.who[i]) == "goes on" && tale.cut_people.contains(&node) != right {
                put("notices", format!("p{i}"), (!right).to_string(), right.to_string());
            }
        }
        // The parts at this moment.
        let worlds: Vec<Course> = [(true, true), (true, false), (false, true), (false, false)]
            .map(|(kind, lasts)| when(p, &b, World::of(kind, lasts, false)))
            .into();
        let parts = all_parts(p, &b, &worlds, true);
        let said = said_parts(&tale.falls, &|n| net.nodes[n].device.clone().expect("a device"));
        // What comes later is told by Rooms when it comes.
        let now = |all: &Parts| Parts { more: Some(false), is_open: false, ..all.clone() };
        if let Some(what) = wrong_parts(&now(&said), &now(&parts)) {
            put(what, String::new(), format!("{:?}", said.first), format!("{:?}", parts.first));
        }
        // The countdown.
        let ends = truth_in_turn(p, &turns);
        let mut gone: Vec<Option<f64>> = vec![None; net.nodes.len()];
        let (mut clock, mut turn) = (0f64, 1);
        loop {
            for (n, gone) in gone.iter_mut().enumerate() {
                if net.rest.up[n] && !tale.state.up[n] {
                    gone.get_or_insert(clock);
                }
            }
            let battery =
                tale.batteries.iter().filter(|b| b.1.is_finite()).min_by(|a, b| a.1.total_cmp(&b.1));
            let battery = battery.map(|b| (f64::from(b.1), b.2 + b.1 * MINUTE + 0.002));
            if let Some((at, own)) = next.filter(|n| turn == 1 && battery.is_none_or(|b| clock + b.0 > n.0)) {
                let wait = tale.batteries.first().map_or(0., |b| b.2);
                tale = Tale::happen(&net, Mishap::Pulled(own.0), wait + (at - clock) as f32 * MINUTE, &tale);
                (clock, turn) = (at, 2);
                continue;
            }
            let Some((minutes, at)) = battery else { break };
            let Some(more) = tale.runs_out(&net, at) else { break };
            (tale, clock) = (more, clock + minutes);
        }
        let mut row = |what: &str, i: usize, node: Option<usize>, end: End| {
            let Some(gone) = node.map(|n| gone[n]) else { return };
            let is_fine = match (gone, end) {
                (_, End::Off | End::NotKnown | End::Later) => true,
                (None, end) => end == End::GoesOn,
                (Some(t), end) => is_same(End::Stops(t), end),
            };
            if !is_fine {
                let sort = |e: End| match e {
                    End::Stops(t) if t < 0.05 => "at once",
                    End::Stops(_) => "later",
                    _ => "never",
                };
                let said = gone.map_or("never", |t| sort(End::Stops(t)));
                put(
                    &format!("{what} in time"),
                    format!("{what} {i}: {gone:?}, {end:?}"),
                    said.into(),
                    sort(end).into(),
                );
            }
        };
        (0..p.devs.len()).filter(is_there).for_each(|i| row("device", i, dev(i), ends.dev[i]));
        (0..p.svcs.len())
            .filter(used)
            .for_each(|i| row("service", i, net.of_service(&id('s', i)), ends.svc[i]));
        (0..p.who.len()).for_each(|i| row("person", i, person(i), ends.who[i]));
    }
    (told, out)
}

#[test]
fn rooms_says_what_is_right() {
    compare_rooms(false);
}

/// The smallest: a UPS that is only planned, a UPS of 333 Wh with its cord in that one, and a server
/// of 10 W on it. In a power cut the server stops after 1998 minutes, and Rooms never says so.
#[test]
#[ignore = "the battery of a UPS that hangs on a planned one never runs down (course in tale.rs)"]
fn rooms_counts_down_behind_a_planned_ups() {
    compare_rooms(true);
}

fn compare_rooms(planned: bool) {
    let mut kinds: Kinds = Kinds::new();
    let only = std::env::var("ONLY").ok();
    let is_asked = |g: &(&str, Has)| only.as_ref().map_or(g.1.status == planned, |o| o == g.0);
    for (name, has) in groups().into_iter().filter(is_asked) {
        let (mut dice, mut told, mut wrong) = (Dice(seed()), 0, 0);
        for _ in 0..rounds(60) {
            let mut p = random(&mut dice, has);
            // With the cord to the wall drawn it can be pulled, and the battery is in use.
            for d in 0..p.devs.len() {
                let is_bare = p.devs[d].rack.is_none() && !p.plugs.iter().any(|c| c.0 == d);
                if is_bare && is_ups(&p.devs[d]) {
                    p.plugs.push((d, None));
                }
            }
            let (n, found) = beside_the_truth(&p, &mut dice);
            (told, wrong) = (told + n, wrong + found.len());
            for (what, _) in found {
                let what = what.split_once(": Rooms [").map_or(what.clone(), |w| w.0.into());
                let is_new = !kinds.contains_key(&what);
                let entry = kinds.entry(what.clone()).or_default();
                entry.0 += 1;
                if is_new {
                    // What is pulled next is another each time, so it is tried some times.
                    let bad = |q: &Plan| {
                        let mut found = (1..9).flat_map(|n| beside_the_truth(q, &mut Dice(n * 77)).1);
                        found.find(|f| f.0.starts_with(&what))
                    };
                    let small = smallest(&p, &|q| !q.devs.is_empty() && bad(q).is_some());
                    entry.1 = match bad(&small) {
                        Some((a, b)) => format!("{a}\n      {b}\n      {}", tell(&small)),
                        None => tell(&p),
                    };
                }
            }
        }
        println!("== {name}: {told} told, {wrong} differ");
    }
    for (what, (n, shown)) in &kinds {
        println!("   {n} x {what}\n      {shown}");
    }
    assert!(kinds.is_empty());
}
