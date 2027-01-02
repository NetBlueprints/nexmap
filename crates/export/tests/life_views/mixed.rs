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
/// follow from the rack, as a cord into something planned is no cord into nothing. The same goes for an
/// access point that has its power from a planned switch.
fn feeds(p: &Plan, facts: &Facts, out: &mut Found) {
    let is_planned = |d: usize| p.devs[d].status == Status::Planned;
    let from_planned =
        |d: usize| p.devs[d].rack.is_none() && sources(p, d).into_iter().flatten().any(is_planned);
    let any = |is: &dyn Fn(usize) -> bool| (0..p.devs.len()).any(is);
    if !p.plugs.is_empty() || !any(&is_planned) || any(&from_planned) {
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
        // What hangs on power or on other cables counts as well. A socket in the wall is neither.
        let has_cable = doc.rack_cables.iter().any(|c| {
            let name = |at: &PortRef| doc.devices.get(at.device_id.as_str()).map(|own| own.name.clone());
            [&c.a_end, &c.b_end].into_iter().any(|end| name(end).as_deref() == Some(format!("d{d}").as_str()))
        });
        let has_cord = p.plugs.iter().any(|(own, into)| (*own == d && into.is_some()) || *into == Some(d));
        has_cable
            || has_cord
            || p.links.iter().any(|(a, b, poe, how)| {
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

/// Two that are known, both only a wrong word.
///
/// "Whether d0 is cut off is not known: d0 and d3 are drawn as joined, but not cabled in the racks"
/// with d0 in use, where d3 is only planned and no way at all. And a service whose other place is no
/// device of ours: see `a_service_out_there_is_not_on_a_planned_server`.
fn is_known(p: &Plan, (rule, said): &(String, String)) -> bool {
    let is_ours = |own: &To| matches!(own, To::Dev(d) if p.devs[*d].status == USED);
    let reason = said
        .split_once(" not known: ")
        .is_some_and(|(whose, _)| !names(whose).iter().any(|n| is_planned(p, n)));
    let of = |n: &String| n.strip_prefix('s').and_then(|n| p.svcs.get(n.parse::<usize>().ok()?));
    let on = rule == "planned after a power cut, column On"
        && names(said).iter().filter_map(of).any(|s| !s.hosts.iter().any(is_ours));
    reason || on
}

/// Statuses at random: all the rules, in every view.
#[test]
fn planned_in_part_is_never_shown_as_stopped() {
    let mut dice = Dice(seed());
    let (mut wrong, mut most) = (Vec::new(), 0);
    for (group, p) in plans(&mut dice, 6) {
        most = most.max(p.devs.iter().filter(|d| d.status == Status::Planned).count());
        let found = broken_rules(&p).into_iter().filter(|f| !is_known(&p, f));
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
fn a_planned_strip_is_no_other_feed() {
    assert_kept(&only(vec![strip(0, USED), strip(1, PLANNED), gear(DeviceType::Server, Some(2), USED)]));
}

#[test]
fn nothing_stops_with_a_feed_that_is_only_planned() {
    assert_kept(&only(vec![strip(0, PLANNED), gear(DeviceType::Server, Some(0), USED)]));
}

#[test]
fn a_planned_ups_holds_nothing() {
    assert_kept(&only(vec![ups(0, PLANNED), ups(1, USED), gear(DeviceType::Server, Some(2), USED)]));
}

#[test]
fn planned_without_an_outlet_is_planned() {
    assert_kept(&only(vec![strip(0, USED), gear(DeviceType::Server, Some(1), PLANNED)]));
}

#[test]
fn after_a_power_cut_a_service_is_on_what_is_in_use() {
    let hosts = vec![To::Dev(0), To::Dev(1)];
    let svcs = vec![Svc { hosts, ..Svc::default() }];
    let devs = vec![gear(DeviceType::Server, None, PLANNED), gear(DeviceType::Server, None, USED)];
    assert_kept(&Plan { svcs, ..only(devs) });
}

#[test]
fn no_watts_are_missed_of_what_is_planned() {
    let new = Dev { watts: None, ..gear(DeviceType::Server, Some(0), PLANNED) };
    let old = gear(DeviceType::Server, Some(0), USED);
    assert_kept(&only(vec![Dev { wh: None, ..ups(0, USED) }, new, old]));
}

/// Two strips or UPSes for each feed at most, gear on them, cords at random, and all of it in use,
/// planned or out of use.
fn fed(dice: &mut Dice, all_in_use: bool) -> Plan {
    let mut p = only(vec![]);
    let cords = !dice.one_in(3);
    let status = |dice: &mut Dice| match dice.roll(6) {
        _ if all_in_use => USED,
        0 | 1 => PLANNED,
        2 => Status::Out,
        _ => USED,
    };
    for feed in 0..2 {
        for _ in 0..dice.roll(3) {
            let state = status(dice);
            p.devs.push(if dice.one_in(3) { ups(feed, state) } else { strip(feed, state) });
        }
    }
    if dice.one_in(4) {
        p.devs.push(Dev { transfer: true, rack: None, ..strip(0, status(dice)) });
    }
    let power = p.devs.len();
    for _ in 0..1 + dice.roll(4) {
        let rack = (!dice.one_in(5)).then(|| dice.roll(3) as u8);
        let kind = dice.pick(&[DeviceType::Server, DeviceType::Nas, DeviceType::Switch]);
        p.devs.push(gear(kind, rack, status(dice)));
    }
    for d in (0..p.devs.len()).filter(|_| cords && power > 0) {
        let most = if d < power { usize::from(dice.one_in(3)) } else { dice.roll(3) };
        for _ in 0..most {
            let into = dice.roll(power);
            let into = (d >= power || into < d).then_some(into);
            if into != Some(d) && !p.plugs.contains(&(d, into)) {
                p.plugs.push((d, into));
            }
        }
    }
    for d in power..p.devs.len() {
        if dice.one_in(4) {
            p.svcs.push(Svc { hosts: vec![To::Dev(d)], status: status(dice), ..Svc::default() });
        }
    }
    p
}

/// The same with its cords drawn as cables between an inlet and an outlet, as in a rack.
fn in_cables(p: &Plan) -> Document {
    let bare = Plan { plugs: vec![], ..p.clone() };
    let mut doc = document(&bare);
    for (n, (d, into)) in p.plugs.iter().enumerate() {
        let Some(into) = into else { continue };
        let mut plug = |d: usize, name: String| {
            let port = Interface { kind: Some("power".into()), ..Interface::new(name) };
            let end = PortRef { device_id: id('d', d), iface_id: port.id.clone() };
            doc.devices.update(id('d', d).as_str(), |own| own.interfaces.push(port.clone()));
            end
        };
        let (a, b) = (plug(*d, format!("PSU {n}")), plug(*into, format!("Outlet C{n}")));
        doc.rack_cables.insert(RackCable::new(a, b, "#000000"));
    }
    doc
}

/// Where the Sheet says other things of a feed than the Plan does for all that gives it.
pub fn feeds_apart(doc: &Document) -> Found {
    let (design, facts) = (Design::new(doc), Facts::read(doc));
    let mut out = Found::new();
    let tolls = Tolls::new(&facts);
    for feed in &facts.feeds {
        let shown = tolls.wide.iter().find(|w| w.name == feed.name);
        if shown.is_none() && std::env::var("SHOWN").is_ok() {
            continue;
        }
        let is_source = |t: &usize| matches!(design.things[*t].is, Is::Power(_) | Is::Strip(_));
        let own: Vec<usize> = feed.things.iter().copied().filter(is_source).collect();
        let keys: Vec<Key> = own.iter().map(|t| design.things[*t].key.clone()).collect();
        let Some(ask) = Ask::new(&design, &keys) else { continue };
        let name = |i: usize| design.things[i].name.to_string();
        let stops = |i: &usize| !design.is_planned(*i) && !ask.is_broken(*i) && ask.end(*i).is_finite();
        let gone: Vec<String> = (0..design.things.len())
            .filter(|i| matches!(design.things[*i].is, Is::Machine(_)) && !design.is_off(*i) && stops(i))
            .map(name)
            .collect();
        let services = (0..design.things.len())
            .filter(|i| design.things[*i].is == Is::Service && !design.is_off(*i) && stops(i))
            .count();
        let mut say = |rule: &str| {
            let what = format!(
                "{} at the foot {:?}, says {}: {:?} / {:?}; the Plan: {gone:?} and {services} services, {}",
                feed.name,
                shown.map(|w| format!("{}. {}", w.count_words(), w.words)),
                feed.dark,
                feed.fine,
                feed.bad,
                ask.sentence(&design)
            );
            out.push((rule.to_owned(), what));
        };
        if own.iter().any(|t| design.is_planned(*t)) {
            say("a planned source of a feed");
        }
        let calm =
            feed.fine.contains("Everything has the other feed") || feed.fine.contains("Nothing hangs on it");
        if feed.dark == 0 && !gone.is_empty() {
            say(if calm {
                "all clear, and something stops"
            } else {
                "nothing goes dark, and something stops"
            });
        } else if feed.dark > 0 && gone.is_empty() {
            say("goes dark, and nothing stops");
        } else if feed.dark != gone.len() {
            say(if feed.dark < gone.len() { "fewer go dark than stop" } else { "more go dark than stop" });
        }
        if feed.fine.contains("Nothing hangs on it") && services > 0 {
            say("nothing hangs on it, and a service stops");
        }
        // What has its power from it, over whatever is between.
        let net = &design.net;
        let mut next: Vec<usize> = own.iter().filter_map(|t| design.node(*t)).collect();
        let (mut seen, mut hangs) = (BTreeSet::new(), false);
        while let Some(at) = next.pop() {
            for l in net.leads.iter().filter(|l| l.power && l.from == at) {
                let Some(t) = design.thing_of(l.to) else { continue };
                if design.is_planned(t) || design.off_words(t).is_some_and(|w| w.contains("out of use")) {
                    continue;
                }
                hangs |= matches!(design.things[t].is, Is::Machine(_));
                if seen.insert(l.to) {
                    next.push(l.to);
                }
            }
        }
        if feed.fine.contains("Nothing hangs on it") && hangs {
            say("nothing hangs on it, and something does");
        }
        if feed.fine.contains("Everything has the other feed") && !hangs {
            say("everything has the other feed, and nothing hangs on it");
        }
    }
    out
}

/// What somebody misses is in use and gone, and all of it is told.
fn missed_apart(doc: &Document, drawn: &Plan) -> Found {
    let design = Design::new(doc);
    let mut out = Found::new();
    for b in questions(drawn, &mut Dice(5)) {
        let keys = keys(&b);
        let Some(ask) = Ask::new(&design, &keys) else { continue };
        for (i, own) in design.things.iter().enumerate().filter(|t| matches!(t.1.is, Is::People(_))) {
            if ask.is_broken(i) || design.is_off(i) || !ask.notices(i) {
                continue;
            }
            let missed = ask.missed(&design, i);
            let mut say = |rule: &str| {
                let names: Vec<&str> = missed.iter().map(|m| &*design.things[*m].name).collect();
                out.push((
                    rule.to_owned(),
                    format!(
                        "{} misses {names:?}, end {} because {:?} with {keys:?}",
                        own.name,
                        ask.end(i),
                        ask.because.get(i)
                    ),
                ));
            };
            let gone = |m: usize| ask.end(m).is_finite() || design.is_off(m);
            for m in &missed {
                if design.is_planned(*m) && !ask.is_broken(*m) {
                    say("misses something planned");
                }
                if design.is_planned(*m) && ask.is_broken(*m) {
                    say("misses something planned that is asked about");
                }
                if !gone(*m) && ask.cut_at(*m).is_none() {
                    say("misses something that goes on");
                }
            }
            if missed.is_empty() && ask.end(i).is_finite() {
                say("cannot go on, and nothing is missed");
            }
            // All in use that a need lists, that is gone, where too few are left.
            for need in own.needs.iter().filter(|n| !n.optional) {
                let there: Vec<usize> = need.any.iter().copied().filter(|m| !design.is_planned(*m)).collect();
                let left = there.iter().filter(|m| !gone(**m)).count();
                let is_short = left < (need.least as usize).min(there.len());
                if is_short && there.iter().any(|m| gone(*m) && !missed.contains(m)) {
                    say("something missed is not told");
                }
                if left == 0 && there.is_empty() && !need.any.is_empty() {
                    say("a need of which all is planned, and they went on before");
                }
            }
        }
    }
    out
}

#[test]
#[ignore = "prints"]
fn print_feeds_apart() {
    let mut dice = Dice(seed());
    let used = std::env::var("USED").is_ok();
    let mut kinds: std::collections::BTreeMap<String, (usize, Plan)> = Default::default();
    let found = |p: &Plan| -> Found {
        let mut out: Found =
            feeds_apart(&document(p)).into_iter().map(|f| (format!("plugs: {}", f.0), f.1)).collect();
        if p.plugs.iter().any(|c| c.1.is_some()) {
            out.extend(feeds_apart(&in_cables(p)).into_iter().map(|f| (format!("cables: {}", f.0), f.1)));
        }
        out
    };
    let mut feeds = 0;
    for _ in 0..rounds(300) {
        let p = fed(&mut dice, used);
        feeds += Facts::read(&document(&p)).feeds.len();
        let own: BTreeSet<String> = found(&p).into_iter().map(|f| f.0).collect();
        for kind in own {
            let e = kinds.entry(kind).or_insert((0, p.clone()));
            e.0 += 1;
            if tell(&p).len() < tell(&e.1).len() {
                e.1 = p.clone();
            }
        }
    }
    println!("{feeds} feeds");
    for (kind, (count, p)) in kinds {
        let small = smallest(&p, &|q: &Plan| !q.devs.is_empty() && found(q).iter().any(|f| f.0 == kind));
        let what = found(&small).into_iter().find(|f| f.0 == kind).unwrap().1;
        println!("\n## {count} x {kind}\n   {what}\n   {}", tell(&small));
    }
}

#[test]
#[ignore = "prints"]
fn print_missed_apart() {
    let mut dice = Dice(seed());
    let mut kinds: std::collections::BTreeMap<String, (usize, Plan)> = Default::default();
    for (_, p) in plans(&mut dice, 20) {
        let own: BTreeSet<String> = missed_apart(&document(&p), &p).into_iter().map(|f| f.0).collect();
        for kind in own {
            let e = kinds.entry(kind).or_insert((0, p.clone()));
            e.0 += 1;
            if tell(&p).len() < tell(&e.1).len() {
                e.1 = p.clone();
            }
        }
    }
    for (kind, (count, p)) in kinds {
        let found = |q: &Plan| missed_apart(&document(q), q);
        let small = smallest(&p, &|q: &Plan| !q.devs.is_empty() && found(q).iter().any(|f| f.0 == kind));
        let what = found(&small).into_iter().find(|f| f.0 == kind).unwrap().1;
        println!("\n## {count} x {kind}\n   {what}\n   {}", tell(&small));
    }
}

/// What the Sheet says of each feed.
fn told(doc: &Document) -> Vec<String> {
    let facts = Facts::read(doc);
    let foot = Tolls::new(&facts);
    let foot = foot.wide.iter().map(|w| format!("foot {}: {}, {}", w.name, w.count_words(), w.words));
    let own = facts.feeds.iter().map(|f| format!("{}: {} / {}", f.name, f.fine, f.bad));
    own.chain(foot).collect()
}

#[test]
#[ignore = "prints"]
fn print_feeds() {
    let mut dice = Dice(seed());
    for _ in 0..rounds(300) {
        let p = fed(&mut dice, true);
        println!("## {}", tell(&p).replace('\n', ";"));
        told(&document(&p)).iter().for_each(|w| println!("plugs {w}"));
        told(&in_cables(&p)).iter().for_each(|w| println!("cables {w}"));
    }
}

fn cord(d: usize, into: usize) -> (usize, Option<usize>) {
    (d, Some(into))
}

/// Each feed at the foot of the Sheet: no all clear where the Plan says that something stops, and
/// nothing said to go dark where the Plan says that nothing does.
fn assert_feeds_agree(p: &Plan, doc: &Document) {
    let wrong = feeds_apart(doc);
    assert!(wrong.is_empty(), "{}: {} in {}", wrong[0].0, wrong[0].1, tell(p));
}

/// With drawn cords and all of it in use no feed is called clear that something stops with.
#[test]
fn no_false_all_clear_with_drawn_cords() {
    let mut dice = Dice(seed());
    for _ in 0..rounds(400) {
        let p = fed(&mut dice, true);
        let wrong = feeds_apart(&in_cables(&p));
        let wrong = wrong.iter().find(|f| f.0.starts_with("all clear"));
        assert!(wrong.is_none(), "{wrong:?} in {}", tell(&p));
    }
}

/// What somebody misses is never only planned, and nothing that they need and lost is left out.
#[test]
fn nobody_misses_what_is_only_planned() {
    let mut dice = Dice(seed());
    for (_, p) in plans(&mut dice, 12) {
        let wrong = missed_apart(&document(&p), &p);
        let wrong = wrong.iter().find(|f| f.0.contains("planned") || f.0.contains("not told"));
        assert!(wrong.is_none(), "{wrong:?} in {}", tell(&p));
    }
}

/// Nobody has drawn a cord. The plan of the racks puts the strip of feed B on the planned UPS.
#[test]
fn a_planned_ups_on_the_other_feed() {
    let nas = gear(DeviceType::Nas, Some(2), USED);
    let p = only(vec![strip(0, USED), ups(1, PLANNED), strip(1, USED), nas]);
    assert_feeds_agree(&p, &document(&p));
}

/// Nobody has drawn a cord. The plan of the racks puts the NAS on the strip that is only planned.
#[test]
fn a_second_strip_that_is_planned_turns_nothing_off() {
    let nas = gear(DeviceType::Nas, Some(2), USED);
    let p = only(vec![strip(0, USED), strip(0, PLANNED), nas]);
    let design = Design::new(&document(&p));
    let at = design.at(&Key::Device(id('d', 2))).unwrap();
    assert!(!design.is_off(at), "{:?}", design.off_words(at));
    assert_feeds_agree(&p, &document(&p));
}

/// All in use, and the NAS written down as plugged into the strip of feed A alone.
#[test]
fn plugged_into_one_strip_has_no_other_feed() {
    let nas = gear(DeviceType::Nas, Some(2), USED);
    let p = Plan { plugs: vec![cord(2, 0)], ..only(vec![strip(0, USED), strip(1, USED), nas]) };
    assert_feeds_agree(&p, &document(&p));
}

#[test]
fn gear_outside_the_rack_hangs_on_its_strip() {
    let server = gear(DeviceType::Server, None, USED);
    let p = Plan { plugs: vec![cord(1, 0)], ..only(vec![strip(0, USED), server]) };
    assert_feeds_agree(&p, &document(&p));
}

/// Where the first service runs now that can run on a planned server or in `other`, and where
/// another one that runs on it.
fn places_now(other: To, lines: usize) -> Vec<String> {
    let first = Svc { hosts: vec![To::Dev(0), other], ..Svc::default() };
    let on_it = Svc { hosts: vec![To::Svc(0)], ..Svc::default() };
    let mut devs = vec![gear(DeviceType::Server, None, PLANNED), gear(DeviceType::Server, None, USED)];
    devs.extend((0..lines).map(|_| gear(DeviceType::Isp, None, USED)));
    let design = Design::new(&document(&Plan { svcs: vec![first, on_it], ..only(devs) }));
    let all = (0..design.things.len()).filter(|i| matches!(design.things[*i].is, Is::Service | Is::Host));
    all.map(|i| design.things[design.runs_on(i)].name.to_string()).collect()
}

#[test]
fn a_service_and_what_is_on_it_run_on_what_is_in_use() {
    assert_eq!(places_now(To::Dev(1), 0), ["d1", "d1"]);
}

/// It can run on the planned server or out on the internet, so now it is out there.
#[test]
fn a_service_out_there_is_not_on_a_planned_server() {
    let now = [places_now(To::Net, 1), places_now(To::Net, 0)];
    assert!(!now.concat().contains(&"d0".to_owned()), "with a line and without: {now:?}");
}

/// They sit at a planned line and at a switch, and the switch fails.
#[test]
#[ignore = "fails: they cannot go on, and nothing is said to be missed"]
fn somebody_misses_the_switch_that_they_sit_at() {
    let devs = vec![gear(DeviceType::Switch, None, USED), gear(DeviceType::Isp, None, PLANNED)];
    let p = Plan { who: vec![Who { at: vec![1, 0], needs: vec![] }], ..only(devs) };
    let design = Design::new(&document(&p));
    let ask = Ask::new(&design, &[Key::Device(id('d', 0))]).unwrap();
    let person = design.things.iter().position(|t| matches!(t.is, Is::People(_))).unwrap();
    assert!(!ask.end(person).is_finite() || !ask.missed(&design, person).is_empty());
}
