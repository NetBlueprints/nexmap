//! What Health counts as lost and the Plan does not call cut off, where no line to the internet is in
//! reach: held against the calculation, and the number against that of Health itself.

use nexmap_export::onesheet::{read::Facts, stops::Tolls};

use super::*;

/// Whether a design that has a way out somewhere counts nothing for a network that has none, as
/// Health does. With `false` every network is looked at by itself.
#[derive(Clone, Copy, PartialEq)]
pub enum Rule {
    AsHealth,
    EachByItself,
}

/// The devices that are ways out: in each network what comes first of a line or an internet
/// gateway, a cloud, a router, firewall or NAT gateway, and a load balancer.
pub fn exits(p: &Plan) -> Vec<bool> {
    use DeviceType::*;
    let n = p.devs.len();
    let is_there = |d: usize| p.devs[d].status == Status::Used;
    let mut net: Vec<usize> = (0..n).collect();
    for _ in 0..n {
        for (a, b, ..) in p.links.iter().filter(|l| is_there(l.0) && is_there(l.1)) {
            let low = net[*a].min(net[*b]);
            (net[*a], net[*b]) = (low, low);
        }
    }
    let is_linked =
        |d: usize| p.links.iter().any(|l| (l.0 == d || l.1 == d) && is_there(l.0) && is_there(l.1));
    let is_beside_a_line = |d: usize| {
        let other = |l: &(usize, usize, bool, How)| if l.0 == d { l.1 } else { l.0 };
        let mut own = p.links.iter().filter(|l| l.0 == d || l.1 == d).map(other);
        own.any(|o| is_there(o) && p.devs[o].kind == Isp)
    };
    let rank = |d: usize| match p.devs[d].kind {
        _ if !is_there(d) || !is_linked(d) => None,
        Isp => Some(0),
        Cloud => Some(1),
        // It is the way to the internet by itself. Beside a line it is only a part of that.
        InternetGateway if !is_beside_a_line(d) => Some(0),
        // Where a line is drawn they are ordinary gear, unless they have a way of their own.
        _ if second::has_own_way(p, d) => Some(0),
        // Beside a line that is there they are gear, and beside what has a way of its own. One that is
        // planned or out of use is no line.
        Modem | Ont | SatelliteTerminal
            if !(0..n)
                .any(|l| net[l] == net[d] && is_there(l) && (is_line(p, l) || second::has_own_way(p, l))) =>
        {
            Some(0)
        }
        Router | Firewall | NatGateway | CellularRouter => Some(2),
        LoadBalancer => Some(3),
        _ => None,
    };
    let best = |of: usize| (0..n).filter(|d| net[*d] == of).filter_map(rank).min();
    (0..n).map(|d| rank(d).is_some() && rank(d) == best(net[d])).collect()
}

/// Which devices are lost at once, in one world.
fn lost_in(p: &Plan, b: &Broken, w: World, rule: Rule) -> Vec<bool> {
    let n = p.devs.len();
    let c = Calc::new(p, b, w);
    let first = when(p, b, w);
    let up: Vec<bool> = (0..n).map(|d| first.ends[0][d].is_some_and(|e| e > 0.)).collect();
    let g = c.groups(&up);
    let exits = exits(p);
    let mut out = vec![false; n];
    for net in 0..n {
        let was = |d: usize| c.calm[d] && c.calm_g[d] == net;
        let before = (0..n).filter(|d| was(*d) && p.devs[*d].kind != DeviceType::Ups).count();
        let has_line = (0..n).any(|d| was(d) && c.outside[d]);
        let own: Vec<usize> = (0..n)
            .filter(|d| was(*d) && up[*d] && is_ours(p, *d) && p.devs[*d].status == Status::Used)
            .collect();
        // Where nothing has stopped and nothing hung on it, nothing is lost.
        let is_whole = (0..n).all(|d| !was(d) || up[d]);
        if has_line || own.is_empty() || is_whole {
            continue;
        }
        let has_exit = (0..n).any(|d| was(d) && exits[d]);
        if has_exit {
            let is_lost = |d: &&usize| !(0..n).any(|e| exits[e] && up[e] && g[e] == g[**d]);
            own.iter().filter(is_lost).for_each(|d| out[*d] = true);
            continue;
        }
        if rule == Rule::AsHealth && exits.contains(&true) {
            continue;
        }
        let size = |d: usize| own.iter().filter(|o| g[**o] == g[d]).count();
        let most = own.iter().map(|d| size(*d)).max().unwrap_or(0);
        // Of two of one size, the one with the first device goes on.
        let stays = own.iter().find(|d| size(**d) == most).map(|d| g[*d]);
        let none_stays = most * 2 < own.len() || most == 1 && before > 2;
        own.iter().filter(|d| none_stays || Some(g[**d]) != stays).for_each(|d| out[*d] = true);
    }
    out
}

/// Which are lost for certain, and are not cut off or without internet.
pub fn strays(p: &Plan, b: &Broken, rule: Rule) -> Vec<bool> {
    let words = truth(p, b).offline;
    // At the first moment no battery is empty, whatever it holds.
    let all = [true, false].map(|kind| lost_in(p, b, World::of(kind, true, false), rule));
    (0..p.devs.len()).map(|d| words[d].is_none() && !b.dev.contains(&d) && all.iter().all(|w| w[d])).collect()
}

type Found = Vec<(String, String)>;

fn beside(p: &Plan, rule: Rule) -> (usize, Found) {
    let doc = document(p);
    let p = &as_built(p);
    let design = Design::new(&doc);
    let facts = Facts::read(&doc);
    let tolls = Tolls::new(&facts);
    // Health looks at the drawing alone, so only where nothing else has a say.
    let is_plain = |d: &Dev| d.status == Status::Used && d.kind != DeviceType::Ups && !is_cloud(d);
    let is_drawing = p.devs.iter().all(is_plain) && p.links.iter().all(|l| l.3 == How::Link && !l.2);
    let points = nexmap_engine::health::single_points(&doc);
    let (mut count, mut out) = (0, Found::new());
    for b in questions(p, &mut Dice(5)) {
        let Some(ask) = Ask::new(&design, &keys(&b)) else { continue };
        let said: Vec<bool> = (0..p.devs.len())
            .map(|d| design.at(&Key::Device(id('d', d))).is_some_and(|at| ask.strays.contains(&at)))
            .collect();
        let own = strays(p, &b, rule);
        count += own.iter().filter(|s| **s).count();
        for d in (0..own.len()).filter(|d| said[*d] != own[*d]) {
            let what = if own[d] { "is left out" } else { "is told for nothing" };
            out.push((what.into(), format!("d{d} with {:?}", keys(&b))));
        }
        let [d] = b.dev[..] else { continue };
        if b.mains || !b.svc.is_empty() {
            continue;
        }
        let lost = ask.carries(&design).lost;
        let toll = tolls.all.iter().find(|t| design.at(&Key::Device(id('d', d))) == Some(t.thing));
        if let Some(sheet) = toll.map(|t| t.how.lost).filter(|n| *n != lost) {
            out.push(("the Sheet and the Plan".into(), format!("d{d}: {sheet} and {lost}")));
        }
        if is_drawing && !matches!(p.devs[d].kind, DeviceType::Isp) {
            // An access point or a camera has its power from the switch, so it stops and is not lost.
            if (0..p.devs.len())
                .any(|o| o != d && design.at(&Key::Device(id('d', o))).is_some_and(|at| ask.end(at) == 0.))
            {
                continue;
            }
            let health = points.iter().find(|s| s.device == id('d', d)).map_or(0, |s| s.isolates);
            // Something that is left alone by the only other one is cut off for the Plan, and Health
            // counts nothing where a network of two is gone, or where it has no way out while another
            // one has.
            let world = World::of(true, true, false);
            let own = lost_in(p, &b, world, rule);
            let words = truth(p, &b).offline;
            let c = Calc::new(p, &b, world);
            let had_line = |d: usize| (0..own.len()).any(|o| c.outside[o] && c.calm_g[o] == c.calm_g[d]);
            let alone = (0..own.len())
                .filter(|o| words[*o] == Some(false) && !had_line(*o) && !own[*o])
                .filter(|o| !exits(p)[*o])
                .count();
            if health != lost && health + alone == lost {
                out.push((
                    "cut off, and not counted by Health".into(),
                    format!("d{d}: {}", ask.sentence(&design)),
                ));
            } else if health != lost {
                let more = if health > lost { "Health counts more" } else { "Health counts less" };
                out.push((
                    more.into(),
                    format!("d{d}: Health {health}, the Plan {lost}, {}", ask.sentence(&design)),
                ));
            }
        }
    }
    (count, out)
}

fn all(rule: Rule) -> usize {
    let mut kinds = Kinds::new();
    let drawing = |p: &mut Plan| {
        let keep: Vec<usize> = (0..p.devs.len()).filter(|d| p.devs[*d].kind != DeviceType::Ups).collect();
        let to = |d: usize| keep.iter().position(|k| *k == d);
        p.devs = keep.iter().map(|d| p.devs[*d].clone()).collect();
        p.links = p.links.iter().filter_map(|l| Some((to(l.0)?, to(l.1)?, false, How::Link))).collect();
        (p.plugs, p.svcs, p.who) = (vec![], vec![], vec![]);
    };
    for (name, has) in groups().into_iter().filter(|(_, has)| !has.providers) {
        let (mut dice, mut told, mut wrong) = (Dice(seed()), 0, 0);
        for round in 0..rounds(100) {
            let mut p = random(&mut dice, has);
            if round % 2 == 1 {
                drawing(&mut p);
            }
            if p.devs.is_empty() {
                continue;
            }
            let (n, found) = beside(&p, rule);
            (told, wrong) = (told + n, wrong + found.len());
            for (what, _) in found {
                let is_new = !kinds.contains_key(&what);
                let entry = kinds.entry(what.clone()).or_default();
                entry.0 += 1;
                if is_new {
                    let bad = |q: &Plan| beside(q, rule).1.into_iter().find(|f| f.0 == what);
                    let small = smallest(&p, &|q| !q.devs.is_empty() && bad(q).is_some());
                    entry.1 = format!("{}\n      {}", bad(&small).unwrap().1, tell(&small));
                }
            }
        }
        println!("== {name}: {told} lost, {wrong} differ");
    }
    for (what, (n, shown)) in &kinds {
        println!("   {n} x {what}\n      {shown}");
    }
    kinds.values().map(|k| k.0).sum()
}

#[test]
#[ignore = "Health leaves out who is cut off where nobody is left to be joined with (health.rs)"]
fn what_health_counts_as_lost() {
    assert_eq!(all(Rule::AsHealth), 0);
}

#[test]
#[ignore = "another rule than the program has: it counts nothing in a network without a way out while another has one"]
fn what_is_lost_in_each_network_by_itself() {
    assert_eq!(all(Rule::EachByItself), 0);
}
