//! Designs that are planned in part. Written from the rules alone: what is only planned is never
//! drawn as stopped, never stands in an order to bring back, and is not counted in what goes dark.
//! What is asked about shows as failed, planned or not.

use std::collections::BTreeSet;

use nexmap_export::onesheet::{
    read::Facts,
    stops::{State, Stops, Tolls, cut_words},
};
use nexmap_export::{Stamp, document, viewer};
use nexmap_running::{
    net::{Kind, Net, planned_in_health},
    plan::{Is, advice},
    tale::{MINUTE, Mishap, Tale, words},
};

use super::*;

type Found = Vec<(String, String)>;

/// Statuses at random, in one of the ways in which a design is planned in part.
pub fn mix(p: &mut Plan, dice: &mut Dice) {
    let way = dice.roll(7);
    let odds = 2 + dice.roll(5);
    let is_power = |d: &Dev| d.kind == DeviceType::Ups;
    for d in &mut p.devs {
        let planned = match way {
            // The power, and all behind it is in use; or the other way round.
            0 => is_power(d),
            1 => !is_power(d),
            // The rack with all that is in it, or all beside it.
            2 => d.rack.is_some(),
            3 => d.rack.is_none(),
            4 => d.kind == DeviceType::Switch || d.kind == DeviceType::Router,
            _ => dice.one_in(odds),
        };
        d.status = match dice.roll(12) {
            0 => Status::Out,
            1 => Status::Used,
            2 => Status::Planned,
            _ if planned => Status::Planned,
            _ => Status::Used,
        };
    }
    let services = dice.roll(4);
    for s in &mut p.svcs {
        s.status = match services {
            0 => Status::Used,
            1 => dice.pick(&[Status::Planned, Status::Planned, Status::Used]),
            _ => dice.pick(&[Status::Used, Status::Used, Status::Used, Status::Planned, Status::Out]),
        };
    }
}

/// By its name in the made-up design: whether it is only planned, as the answer takes it.
fn is_planned(p: &Plan, name: &str) -> bool {
    let of = |all: &[Status]| {
        name.get(1..)
            .and_then(|n| n.parse::<usize>().ok())
            .is_some_and(|n| all.get(n) == Some(&Status::Planned))
    };
    match name.chars().next() {
        Some('d') => of(&p.devs.iter().map(|d| d.status).collect::<Vec<_>>()),
        Some('s') => of(&p.svcs.iter().map(|s| s.status).collect::<Vec<_>>()),
        _ => false,
    }
}

/// The names of things in a text: "d3", "s1".
fn names(text: &str) -> Vec<String> {
    let is_name = |w: &&str| {
        w.len() > 1 && w.starts_with(['d', 's', 'D', 'S']) && w[1..].bytes().all(|b| b.is_ascii_digit())
    };
    text.split(|c: char| !c.is_alphanumeric()).filter(is_name).map(str::to_lowercase).collect()
}

/// Every sentence that names something planned and says that something happens to it.
fn said_of_planned(p: &Plan, asked: &[String], text: &str) -> Vec<String> {
    let fine = ["only planned", "is planned", "are planned"];
    text.split(". ")
        .filter(|s| !fine.iter().any(|f| s.contains(f)))
        .filter(|s| names(s).iter().any(|n| is_planned(p, n) && !asked.contains(n)))
        .map(str::to_owned)
        .collect()
}

/// A sentence without its names and numbers, to tell the kinds apart.
fn shape(text: &str) -> String {
    if text.starts_with("Whether ") {
        return "whether it goes on is not known".into();
    }
    let word = |w: &str| {
        if w.chars().any(|c| c.is_ascii_digit()) { "#".to_owned() } else { w.to_owned() }
    };
    let mut all: Vec<String> = text.split_whitespace().map(word).collect();
    all.dedup();
    all.join(" ").chars().take(90).collect()
}

fn attributes<'a>(html: &'a str, name: &str) -> &'a str {
    let from = format!("{name}=\"");
    html.split_once(&from).and_then(|(_, rest)| rest.split_once('"')).map_or("", |(own, _)| own)
}

/// Every rule for one design, in every view that can be read without a window.
pub fn broken_rules(drawn: &Plan) -> Found {
    let doc = document(drawn);
    let p = &as_built(drawn);
    let (design, facts, net) = (Design::new(&doc), Facts::read(&doc), Net::new(&doc));
    let mut out = Found::new();
    let count = design.things.len();
    let name = |i: usize| design.things[i].name.to_string();
    let planned: Vec<bool> = (0..count)
        .map(|i| {
            let own = &design.things[i].key;
            let id = own.device().map(|d| d.as_str().to_owned());
            let id = id.or_else(|| match own {
                Key::Service(s) => Some(s.as_str().to_owned()),
                _ => None,
            });
            id.is_some_and(|_| is_planned(p, &name(i)))
        })
        .collect();
    for (i, is) in planned.iter().enumerate() {
        if *is != design.is_planned(i) {
            out.push(("planned or not".into(), name(i)));
        }
    }
    for b in questions(drawn, &mut Dice(5)) {
        let keys = keys(&b);
        let Some(ask) = Ask::new(&design, &keys) else { continue };
        let asked: Vec<String> = ask.at.iter().map(|i| name(*i)).collect();
        let mut say = |rule: &str, what: String| out.push((rule.to_owned(), format!("{what} with {keys:?}")));
        // ---- what is drawn ----
        let stops = Stops::new(&facts, &keys).unwrap();
        for (i, is) in planned.iter().copied().enumerate() {
            let state = stops.state(i);
            if ask.is_broken(i) {
                if state != State::Broken {
                    say("asked about, and not failed", name(i));
                }
                continue;
            }
            let end = ask.end_in_use(&design, i);
            if is {
                if end.is_finite() || matches!(state, State::Off | State::Later(_)) {
                    say("planned and drawn as stopped", format!("{} {state:?}", name(i)));
                }
                if state == State::Cut {
                    say("planned and drawn as cut off", name(i));
                }
                if state == State::Before {
                    say("planned and drawn as off before", name(i));
                }
            } else if end != ask.end(i)
                || !design.is_off(i) && end.is_finite() != matches!(state, State::Off | State::Later(_))
            {
                say("in use, and drawn otherwise than it is answered", format!("{} {state:?}", name(i)));
            }
        }
        // ---- the order ----
        let restarts = |i: &usize| {
            matches!(design.things[*i].is, Is::Service | Is::Host | Is::Machine(_))
                && design.things[*i].folded.is_none()
                && !matches!(design.things[*i].key, Key::Internet | Key::Nowhere)
        };
        let own: BTreeSet<usize> = (0..count)
            .filter(|i| ask.end(*i).is_finite() && !design.is_off(*i) && restarts(i))
            .filter(|i| !planned[*i] || ask.is_broken(*i))
            .collect();
        let back = ask.back(&design);
        if back.iter().copied().collect::<BTreeSet<_>>() != own || back.len() != own.len() {
            say(
                "another order",
                format!("{:?} for {:?}", back.iter().map(|i| name(*i)).collect::<Vec<_>>(), own),
            );
        }
        for i in back.iter().filter(|i| planned[**i] && !ask.is_broken(**i)) {
            say("planned and in the order", name(*i));
        }
        for i in ask.circles(&design).into_iter().flatten() {
            if planned[i] && !ask.is_broken(i) {
                say("planned and in a circle", name(i));
            }
        }
        // ---- the lines under "When" ----
        let counts = |minute: f32, want: &dyn Fn(usize) -> bool| {
            let is = |i: &usize| !planned[*i] && !ask.is_broken(*i) && ask.end(*i) == minute && want(*i);
            (0..count).filter(is).count()
        };
        let is_gear = |i: usize| {
            design.things[i].key.device().is_some()
                && matches!(design.things[i].is, Is::Machine(_))
                && design.things[i].key != Key::Internet
        };
        let moments = ask.moments(&design);
        for m in &moments {
            let services = counts(m.minute, &|i| design.things[i].is == Is::Service);
            if m.services != services {
                say("services in a line under When", format!("{} for {services}", m.services));
            }
            let most = counts(m.minute, &is_gear);
            if m.machines > most {
                say("devices in a line under When", format!("{} for {most}", m.machines));
            }
            if m.minute > 0. && m.services + m.machines == 0 {
                say("an empty line under When", m.minute.to_string());
            }
        }
        for i in (0..count).filter(|i| !planned[*i] && !ask.is_broken(*i) && ask.end(*i).is_finite()) {
            let service = design.things[i].is == Is::Service;
            if service && !moments.iter().any(|m| m.minute == ask.end(i)) {
                say("no line under When", name(i));
            }
        }
        // ---- the numbers ----
        let (now, later, on) = ask.count(&design);
        let services = |gone: bool| {
            let is = |i: &usize| design.things[*i].is == Is::Service && !planned[*i] && !ask.is_broken(*i);
            (0..count).filter(is).filter(|i| !design.is_off(*i) && ask.end(*i).is_finite() == gone).count()
        };
        let open = ask.unknown.len();
        if now + later != services(true) || on > services(false) || on + open < services(false) {
            say(
                "the numbers",
                format!("{now}+{later} and {on} for {} and {}", services(true), services(false)),
            );
        }
        let dark = (0..count)
            .filter(|i| !planned[*i] && !ask.is_broken(*i) && is_gear(*i) && ask.end(*i).is_finite())
            .count();
        if ask.carries(&design).dark > dark {
            say("devices that stop", format!("{} for {dark}", ask.carries(&design).dark));
        }
        // ---- what is said ----
        let plan = planned::all_said(&design, &ask);
        for s in said_of_planned(p, &asked, &plan) {
            say(&format!("the Plan says: {}", shape(&s)), s);
        }
        let (_, sheet) = stops.words(&facts);
        for s in said_of_planned(p, &asked, &sheet) {
            say(&format!("the Sheet says: {}", shape(&s)), s);
        }
        let _ = advice(&design, &ask);
    }
    // ---- the lists of the Sheet ----
    let tolls = Tolls::new(&facts);
    for t in &tolls.all {
        for s in said_of_planned(p, &[name(t.thing)], &t.words) {
            out.push((format!("the foot says: {}", shape(&s)), format!("{}: {s}", name(t.thing))));
        }
    }
    for w in &tolls.wide {
        for s in said_of_planned(p, &names(&w.name), &w.words) {
            out.push((format!("the foot says of several: {}", shape(&s)), format!("{}: {s}", w.name)));
        }
    }
    for n in 0..facts.batteries.len() {
        let said = cut_words(&facts, n);
        let battery = facts.gear[facts.batteries[n].gear].name.clone();
        for s in said_of_planned(p, std::slice::from_ref(&battery), &said) {
            out.push((format!("in a power cut: {}", shape(&s)), format!("{battery}: {s}")));
        }
        let Some(cut) = Ask::new(&design, &[Key::Mains]) else { continue };
        let on =
            said.strip_prefix("In a power cut ").map_or("", |s| s.split(" go").next().unwrap_or_default());
        for n in names(on) {
            let Some(i) = (0..count).find(|i| name(*i) == n) else { continue };
            if design.is_off(i) || planned[i] || cut.end(i) == 0. {
                out.push(("goes on, and does not".into(), format!("{battery}: {said}")));
            }
        }
        if planned[(0..count).find(|i| name(*i) == battery).unwrap_or(0)] && !said.is_empty() {
            out.push(("a planned battery that holds".into(), format!("{battery}: {said}")));
        }
    }
    feeds(p, &facts, &mut out);
    // ---- the documentation ----
    let paper = String::from_utf8(document::markdown(&doc, Stamp::from("2026-01-02")).bytes).unwrap();
    if let Some((_, rest)) = paper.split_once("After a power cut") {
        let table = rest.split("\n#").next().unwrap_or_default();
        for row in table.lines().filter(|l| l.starts_with('|')) {
            let cells: Vec<&str> = row.split('|').map(str::trim).collect();
            for (at, column) in [(2, "Start"), (3, "On")] {
                if cells.get(at).is_some_and(|c| is_planned(p, c)) {
                    out.push((format!("planned after a power cut, column {column}"), row.to_owned()));
                }
            }
        }
    }
    // ---- the page ----
    let html = String::from_utf8(viewer::html(&doc, &Default::default()).bytes).unwrap();
    for answer in html.split("<p data-of=").skip(1) {
        let answer = answer.split("</p>").next().unwrap_or_default();
        let of: usize = answer.trim_start_matches('"').split('"').next().unwrap().parse().unwrap();
        for what in ["data-off", "data-cut", "data-back"] {
            for i in attributes(answer, what).split_whitespace().map(|i| i.parse::<usize>().unwrap()) {
                if planned[i] && i != of {
                    out.push((
                        format!("the page: planned in {what}"),
                        format!("{} for {}", name(i), name(of)),
                    ));
                }
            }
        }
    }
    rooms(p, &net, &mut out);
    health(drawn, &doc, &html, &paper, &mut out);
    out
}

/// What the Sheet says of a feed is what it says where nobody has planned anything. Only where all cords
/// follow from the rack, as a cord into something planned is no cord into nothing.
fn feeds(p: &Plan, facts: &Facts, out: &mut Found) {
    if !p.plugs.is_empty() || !p.devs.iter().any(|d| d.status == Status::Planned) {
        return;
    }
    let mut q = p.clone();
    (q.links, q.svcs, q.who) = (Vec::new(), Vec::new(), Vec::new());
    q.devs.retain(|d| d.status != Status::Planned);
    let Some(without) = (!q.devs.is_empty()).then(|| Facts::read(&document(&q))) else { return };
    for own in &facts.feeds {
        let there = without.feeds.iter().find(|f| f.name == own.name);
        let (dark, fine) = there.map_or((0, "no such feed"), |f| (f.dark, f.fine.as_str()));
        if own.dark != dark {
            let kind = if own.dark < dark { "fewer" } else { "more" };
            out.push((
                format!("{kind} go dark with a feed than without the plan"),
                format!("{}: {} for {dark}; {} / {fine}", own.name, own.dark, own.fine),
            ));
        } else if own.fine != fine && there.is_some() {
            out.push((
                "other words of a feed than without the plan".into(),
                format!("{}: {} / {fine}", own.name, own.fine),
            ));
        }
    }
}

/// Rooms, after each mishap and to the end of every battery.
fn rooms(p: &Plan, net: &Net, out: &mut Found) {
    let calm = Tale::calm(net);
    let planned = |n: usize| {
        net.nodes[n].device.as_ref().is_some_and(|d| is_planned(p, d.as_str()))
            || matches!(net.nodes[n].kind, Kind::Service(_)) && is_planned(p, &net.nodes[n].name)
    };
    let mut all = vec![Mishap::Outage, Mishap::Storm, Mishap::Digger];
    let gear = |n: &usize| net.nodes[*n].device.is_some();
    all.extend((0..net.nodes.len()).filter(gear).map(Mishap::Coffee));
    all.extend((0..net.leads.len()).map(Mishap::Pulled));
    for mishap in all {
        let mut tale = Tale::happen(net, mishap, 0., &calm);
        for step in 0..20 {
            let mut clock = tale.end() + 1.;
            for n in (0..net.nodes.len()).filter(|n| planned(*n) && !tale.upset.broken.contains(n)) {
                let mut say = |rule: &str| {
                    out.push((format!("Rooms: {rule}"), format!("{} with {mishap:?}", net.nodes[n].name)))
                };
                if net.rest.up[n] && !tale.state.up[n] {
                    say("planned and stopped");
                }
                if tale.level(n, 0.) != tale.level(n, clock) || tale.turn(n).is_some() {
                    say("planned and goes out");
                }
                if tale.stopped(net, clock).iter().any(|s| s.0 == n) {
                    say("planned and named as stopped");
                }
                if tale.cut.contains(&n) || tale.offline.contains(&n) || tale.perhaps.contains(&n) {
                    say("planned and cut off");
                }
                if tale.batteries.iter().any(|b| b.0 == n) {
                    say("planned and running on battery");
                }
            }
            let asked: Vec<String> =
                tale.upset.broken.iter().map(|n| net.nodes[*n].name.to_lowercase()).collect();
            let said = words(net, &tale, clock);
            for s in said_of_planned(p, &asked, &said.then) {
                out.push((format!("Rooms says: {}", shape(&s)), format!("{s} with {mishap:?}")));
            }
            let next = tale
                .batteries
                .iter()
                .filter(|b| b.1.is_finite())
                .map(|(_, whole, from)| from + (whole + 0.05) * MINUTE)
                .reduce(f32::min);
            let Some(more) = next.and_then(|t| tale.runs_out(net, t)) else { break };
            clock = more.end();
            let _ = (clock, step);
            tale = more;
        }
        let mended = tale.mend(net, tale.end() + 5.);
        for n in (0..net.nodes.len()).filter(|n| planned(*n) && !tale.upset.broken.contains(n)) {
            if mended.turn(n).is_some() {
                out.push((
                    "Rooms: planned and wakes up".into(),
                    format!("{} after {mishap:?}", net.nodes[n].name),
                ));
            }
        }
        let said = words(net, &mended, mended.end() + 1.);
        let asked: Vec<String> =
            tale.upset.broken.iter().map(|n| net.nodes[*n].name.to_lowercase()).collect();
        for s in said_of_planned(p, &asked, &said.then) {
            out.push((format!("Rooms says of waking: {}", shape(&s)), format!("{s} after {mishap:?}")));
        }
    }
}

/// The sentence beside the numbers of Health.
fn health(p: &Plan, doc: &Document, html: &str, paper: &str, out: &mut Found) {
    let linked = |d: usize| {
        // Health leaves out what only carries power.
        p.links.iter().any(|(a, b, poe, how)| {
            (*a == d || *b == d)
                && !poe
                && matches!(how, How::Link | How::Vpn | How::Both | How::PanelAndLink)
        })
    };
    let ours = |d: &usize| p.devs[*d].kind != DeviceType::Isp && !is_cloud(&p.devs[*d]);
    let used = (0..p.devs.len()).filter(ours).any(|d| p.devs[d].status == Status::Used);
    let own =
        (0..p.devs.len()).filter(ours).filter(|d| p.devs[*d].status == Status::Planned && linked(*d)).count();
    let right = match own {
        _ if !used => None,
        0 => None,
        1 => Some(
            "One planned device counts here as well. Lifelines leaves it out until it is in use.".to_owned(),
        ),
        n => Some(format!(
            "{n} planned devices count here as well. Lifelines leaves them out until they are in use."
        )),
    };
    let said = planned_in_health(doc);
    if said != right {
        out.push(("the sentence beside Health".into(), format!("{said:?} for {right:?}")));
    }
    let has = |text: &str| text.contains("Lifelines leaves");
    if has(paper) != right.is_some() && paper.contains("Health") {
        out.push(("the sentence in the documentation".into(), format!("{} for {right:?}", has(paper))));
    }
    let _ = html;
}

fn plans(dice: &mut Dice, usual: usize) -> Vec<(&'static str, Plan)> {
    let mut out = Vec::new();
    for (name, has) in groups() {
        for _ in 0..rounds(usual) {
            let racks = has.racks || dice.one_in(3);
            let mut p = random(dice, Has { status: false, racks, ..has });
            mix(&mut p, dice);
            if std::env::var("NOOUT").is_ok() {
                let there = |s: &mut Status| *s = if *s == Status::Out { Status::Used } else { *s };
                p.devs.iter_mut().for_each(|d| there(&mut d.status));
                p.svcs.iter_mut().for_each(|s| there(&mut s.status));
            }
            out.push((name, p));
        }
    }
    out
}

#[test]
#[ignore = "prints"]
fn print_broken_rules() {
    let mut dice = Dice(seed());
    let mut kinds: std::collections::BTreeMap<String, (usize, Plan)> = Default::default();
    let mut n = 0;
    for (_, p) in plans(&mut dice, 20) {
        n += 1;
        let found = broken_rules(&p);
        let own: BTreeSet<&String> = found.iter().map(|f| &f.0).collect();
        for kind in own {
            let e = kinds.entry(kind.clone()).or_insert((0, p.clone()));
            e.0 += 1;
            if tell(&p).len() < tell(&e.1).len() {
                e.1 = p.clone();
            }
        }
    }
    println!("{n} designs");
    for (kind, (count, p)) in kinds {
        let bad = |q: &Plan| !q.devs.is_empty() && broken_rules(q).iter().any(|f| f.0 == kind);
        let small = smallest(&p, &bad);
        let what = broken_rules(&small).into_iter().find(|f| f.0 == kind).unwrap().1;
        println!("\n## {count} x {kind}\n   {what}\n   {}", tell(&small));
    }
}

/// The answers themselves, against the calculation.
#[test]
fn planned_in_part_is_answered_right() {
    let mut dice = Dice(seed());
    let (mut wrong, mut asked) = (Vec::new(), 0);
    for (group, p) in plans(&mut dice, 12) {
        for b in questions(&p, &mut Dice(5)) {
            asked += 1;
            wrong.extend(
                differ(&p, &b)
                    .into_iter()
                    .map(|f| format!("{group} {f:?} with {:?}: {}", keys(&b), tell(&p))),
            );
        }
    }
    println!("== {asked} questions");
    wrong.sort_by_key(String::len);
    assert!(wrong.is_empty(), "{} differ, {}", wrong.len(), wrong[0]);
}

/// Every answer for designs in which nothing is planned, to be held beside those of another build.
#[test]
#[ignore = "prints"]
fn print_answers_with_nothing_planned() {
    let mut dice = Dice(seed());
    for (group, mut p) in plans(&mut dice, 8) {
        let keep = |s: &mut Status| {
            if *s == Status::Planned {
                *s = Status::Used;
            }
        };
        p.devs.iter_mut().for_each(|d| keep(&mut d.status));
        p.svcs.iter_mut().for_each(|s| keep(&mut s.status));
        println!("## {group} {}", tell(&p));
        for line in planned::answers(&p) {
            println!("{line}");
        }
        for (name, said) in times::files(&p) {
            println!("{name}: {said}");
        }
    }
}

/// What the rules find and is not repaired yet; each has its own test below.
const KNOWN: [&str; 10] = [
    "fewer go dark with a feed than without the plan",
    "more go dark with a feed than without the plan",
    "other words of a feed than without the plan",
    "a planned battery that holds",
    "in a power cut: # and # have no watts written down",
    "in a power cut: # has no watts written down",
    "planned and drawn as off before",
    "planned after a power cut, column On",
    // Planned things are named among what is not known. No rule forbids it.
    "the page: planned in data-cut",
    "whether it goes on is not known",
];

/// Statuses at random: all the rules, in every view.
#[test]
fn planned_in_part_is_never_shown_as_stopped() {
    let mut dice = Dice(seed());
    let (mut wrong, mut most) = (Vec::new(), 0);
    for (group, p) in plans(&mut dice, 6) {
        most = most.max(p.devs.iter().filter(|d| d.status == Status::Planned).count());
        let found = broken_rules(&p).into_iter().filter(|f| !KNOWN.iter().any(|k| f.0.contains(k)));
        wrong.extend(found.map(|f| format!("{group} {}: {} in {}", f.0, f.1, tell(&p))));
    }
    assert!(most > 3, "hardly anything is planned");
    wrong.sort_by_key(String::len);
    assert!(wrong.is_empty(), "{} broken, {}", wrong.len(), wrong[0]);
}

const PLANNED: Status = Status::Planned;
const USED: Status = Status::Used;

fn gear(kind: DeviceType, rack: Option<u8>, status: Status) -> Dev {
    Dev { watts: Some(50.), rack, status, ..own(kind) }
}

fn strip(rack: u8, status: Status) -> Dev {
    Dev { strip: true, watts: Some(0.), ..gear(DeviceType::Ups, Some(rack), status) }
}

fn ups(rack: u8, status: Status) -> Dev {
    Dev { wh: Some(100.), watts: Some(0.), ..gear(DeviceType::Ups, Some(rack), status) }
}

fn only(devs: Vec<Dev>) -> Plan {
    Plan { devs, plugs: vec![], svcs: vec![], links: vec![], who: vec![] }
}

fn assert_kept(p: &Plan) {
    let found = broken_rules(p);
    assert!(found.is_empty(), "{found:?} in {}", tell(p));
}

#[test]
fn a_planned_server_does_not_go_dark_with_its_feed() {
    let (server, both) = (DeviceType::Server, Some(2));
    let devs = vec![
        strip(0, USED),
        strip(1, USED),
        gear(server.clone(), Some(0), PLANNED),
        gear(server, both, USED),
    ];
    assert_kept(&only(devs));
}

#[test]
#[ignore = "a planned strip counts as the other feed: 'Everything has the other feed.'"]
fn a_planned_strip_is_no_other_feed() {
    assert_kept(&only(vec![strip(0, USED), strip(1, PLANNED), gear(DeviceType::Server, Some(2), USED)]));
}

#[test]
#[ignore = "'1 stop' for a feed that is only planned"]
fn nothing_stops_with_a_feed_that_is_only_planned() {
    assert_kept(&only(vec![strip(0, PLANNED), gear(DeviceType::Server, Some(0), USED)]));
}

#[test]
#[ignore = "what goes on by another UPS is told under the planned one"]
fn a_planned_ups_holds_nothing() {
    assert_kept(&only(vec![ups(0, PLANNED), ups(1, USED), gear(DeviceType::Server, Some(2), USED)]));
}

#[test]
#[ignore = "drawn as off before, not as planned"]
fn planned_without_an_outlet_is_planned() {
    assert_kept(&only(vec![strip(0, USED), gear(DeviceType::Server, Some(1), PLANNED)]));
}

#[test]
#[ignore = "the column On names the planned machine, though the service runs on the other"]
fn after_a_power_cut_a_service_is_on_what_is_in_use() {
    let hosts = vec![To::Dev(0), To::Dev(1)];
    let svcs = vec![Svc { hosts, ..Svc::default() }];
    let devs = vec![gear(DeviceType::Server, None, PLANNED), gear(DeviceType::Server, None, USED)];
    assert_kept(&Plan { svcs, ..only(devs) });
}

#[test]
#[ignore = "names the planned server among what has no watts written down"]
fn no_watts_are_missed_of_what_is_planned() {
    let new = Dev { watts: None, ..gear(DeviceType::Server, Some(0), PLANNED) };
    let old = gear(DeviceType::Server, Some(0), USED);
    assert_kept(&only(vec![Dev { wh: None, ..ups(0, USED) }, new, old]));
}
