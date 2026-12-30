//! Every view beside every other: the Plan, the Sheet, Rooms and the page, asked the same.

use nexmap_export::onesheet::{read::Facts, stops::Stops};
use nexmap_model::*;
use nexmap_running::{
    cut::Ways,
    net::Net,
    plan::{Ask, Design, Key},
    tale::{Mishap, Tale, words},
};

/// One way of saying what stops beside another, for one thing that is gone.
pub fn views(
    doc: &Document,
    only: Option<&Key>,
    out: &mut std::collections::BTreeMap<&'static str, (usize, String)>,
    page: Option<&str>,
) -> usize {
    use nexmap_running::plan::{Is, Weights};
    let (design, net, facts) = (Design::new(doc), Net::new(doc), Facts::read(doc));
    let ways = Ways::new(doc, &net);
    let calm = Tale::calm(&net);
    let weights = Weights::new(&design, &Default::default()).unwrap();
    let mut note = |what: &'static str, words: String| {
        let own = out.entry(what).or_insert((0, String::new()));
        own.0 += 1;
        if own.1.is_empty() || words.len() < own.1.len() {
            own.1 = words;
        }
    };
    let mut asked = 0;
    for (at, thing) in design.things.iter().enumerate() {
        if matches!(thing.is, Is::People(_))
            || thing.key == Key::Nowhere
            || thing.folded.is_some()
            || design.is_off(at)
        {
            continue;
        }
        if only.is_some_and(|k| *k != thing.key) {
            continue;
        }
        let Some(ask) = Ask::new(&design, std::slice::from_ref(&thing.key)) else { continue };
        let ask = ask.and_cut(&design, &ways);
        asked += 1;
        let who = |i: &usize| if let Is::People(n) = design.things[*i].is { n } else { 0 };
        let noticing: u32 = (0..design.things.len()).filter(|i| ask.notices(*i)).map(|i| who(&i)).sum();
        let (now, later, _) = ask.count(&design);
        let name = &thing.name;
        let row = weights.all.iter().find(|w| w.thing == at).map_or((0, 0), |w| (w.services, w.people));
        if row != (now + later, noticing) {
            note(
                "weights against the plan (services, who notices)",
                format!(
                    "{name}: list {row:?}, asked {:?}, cut people {}",
                    (now + later, noticing),
                    ask.cut_people.len()
                ),
            );
        }
        let sentence = ask.sentence(&design);
        let dark = ask.dark(&design);
        let quiet = sentence.starts_with("Nothing else stops");
        if quiet && noticing > 0 {
            note(
                "the plan says nothing else stops, and somebody notices",
                format!("{name}: {sentence} / {noticing}"),
            );
        }
        // The sheet: the same question, in its own words.
        if let Some(stops) = Stops::new(&facts, std::slice::from_ref(&thing.key)) {
            let said = stops.words(&facts).1;
            let number = |after: &str| -> usize {
                said.find(after)
                    .and_then(|e| said[..e].trim_end().rsplit(' ').next()?.parse().ok())
                    .unwrap_or(0)
            };
            let sheet = number("device stops").max(number("devices stop"));
            let first = (0..design.things.len())
                .filter(|i| {
                    !ask.is_broken(*i)
                        && ask.end(*i) <= 0.
                        && matches!(design.things[*i].is, Is::Machine(_))
                        && design.things[*i].key.device().is_some()
                })
                .count();
            if sheet != first {
                note(
                    "devices that stop at once: sheet against the plan",
                    format!("{name}: sheet {said:?}, plan {first} at once"),
                );
            }
            if sheet == 0 && dark > first && !said.contains("later") {
                note(
                    "the sheet is silent about devices that stop later",
                    format!("{name}: sheet {said:?}, plan {sentence:?}"),
                );
            }
        }
        // The rooms, at the first moment.
        let nodes: Vec<usize> = design.node(at).into_iter().collect();
        if let [node] = nodes.as_slice() {
            let line = matches!(thing.is, Is::Line);
            let mishap = if *node == 0 {
                Mishap::Outage
            } else if line {
                Mishap::Digger
            } else {
                Mishap::Coffee(*node)
            };
            if line && net.nodes.iter().filter(|n| n.kind == nexmap_running::net::Kind::Line).count() > 1 {
                continue;
            }
            let tale = Tale::happen(&net, mishap, 0., &calm).and_cut(&net, &ways);
            let said = words(&net, &tale, 1e6).then;
            let stopped = tale.stopped(&net, 1e6);
            let services = stopped.iter().filter(|(i, _)| net.counts_as_service(*i)).count();
            if services != now {
                note(
                    "services at once: rooms against the plan",
                    format!("{name}: rooms {services}, plan {now}"),
                );
            }
            if (said.contains("Nothing has stopped") || said.contains("Nothing else stops"))
                && (now + later + dark > 0 || !ask.cut.is_empty())
            {
                note(
                    "the rooms say that nothing stops",
                    format!("{name}: rooms {said:?}, plan {sentence:?}"),
                );
            }
            for p in &net.people {
                let i = design.at(&Key::Person(p.id.clone())).unwrap();
                let plan = ask.end(i) <= 0. || ask.cut_people.contains(&i);
                if tale.goes_on(p.node, 1e6) == plan {
                    note(
                        "people: rooms against the plan",
                        format!("{name}: {} plan says stops {plan}", p.name),
                    );
                }
            }
        }
        if let Some(page) = page {
            let has = page.contains(&format!("data-of=\"{at}\""));
            let shown = page.contains(&format!("data-t=\"{at}\""));
            if shown && !has && (now + later + dark + ask.cut.len() > 0 || noticing > 0) {
                note(
                    "the page says that nothing else stops",
                    format!("{name}: {sentence} {noticing} notice"),
                );
            }
        }
        // Afterwards: nothing before what it needs.
        let back = ask.back(&design);
        let turn = |i: usize| back.iter().position(|b| *b == i);
        for (n, own) in back.iter().enumerate() {
            let t = &design.things[*own];
            for need in t.needs.iter().filter(|n| !n.optional && n.any.len() == 1) {
                if let Some(m) = turn(need.any[0]).filter(|m| *m > n) {
                    // In a circle one of them has to be first.
                    let round = design.net.circles().iter().any(|c| c.len() > 1);
                    if !round {
                        note(
                            "the order has something before what it needs",
                            format!(
                                "{name}: {} is {} and needs {}, which is {}",
                                t.name,
                                n + 1,
                                design.things[need.any[0]].name,
                                m + 1
                            ),
                        );
                    }
                }
            }
            let round = !design.net.circles().is_empty();
            if let Some(on) = t.on.and_then(turn).filter(|m| *m > n && !round) {
                note(
                    "the order has something before what it runs on",
                    format!("{name}: {} before {}", t.name, design.things[back[on]].name),
                );
            }
        }
    }
    asked
}

pub fn options() -> nexmap_export::diagram::DiagramOptions {
    Default::default()
}
