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
#[ignore = "Rooms takes what is only planned for a way, and some that is not known for certain (tale.rs)"]
fn rooms_says_what_the_plan_says_everywhere() {
    assert_eq!(all(&groups()), 0);
}

/// What is said of the parts at the first moment, where no battery has a say: one sentence in both,
/// with the same reason.
#[test]
#[ignore = "Rooms says that a load is not known wherever the parts are open (Falls::new in tale.rs)"]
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
