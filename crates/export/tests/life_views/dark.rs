//! Why something in a rack has no power before anything happens. The sentence is read against the
//! design, and then what it says is missing is put there: after that the thing has to have power.

use nexmap_rack::gear::{Feed, feed_of_source, is_pdu, is_transfer_switch};

use super::*;

/// Racks with few outlets, planned and unused strips, and half of the time a second rack.
fn some(dice: &mut Dice, n: usize) -> (Plan, Document) {
    let (mut p, _, few) = feeds::drawn(dice, n);
    let is_cabled = dice.one_in(2);
    if is_cabled {
        p = feeds::with_cables(&p);
    }
    let mut doc = if is_cabled { feeds::cabled(&p) } else { document(&p) };
    if few > 0 || dice.one_in(2) {
        feeds::few_outlets(&mut doc, &mut Dice(few + 1));
    }
    // Some outlets are for another plug.
    if dice.one_in(4) {
        for own in doc.devices.ids().cloned().collect::<Vec<_>>() {
            let every = 1 + dice.roll(3);
            doc.devices.update(own.as_str(), |d| {
                let outlets = d.interfaces.iter_mut().filter(|p| p.name.starts_with("Outlet"));
                outlets.step_by(every).for_each(|p| p.kind = Some("C19 outlet".into()));
            });
        }
    }
    if dice.one_in(2) {
        let two = Rack::new("R2", 48);
        let id = two.id.clone();
        doc.racks.insert(two);
        for own in doc.devices.ids().cloned().collect::<Vec<_>>() {
            if dice.one_in(3) {
                doc.devices.update(own.as_str(), |d| d.rack_id = d.rack_id.as_ref().map(|_| id.clone()));
            }
        }
    }
    (p, doc)
}

fn is_used(d: &Device) -> bool {
    d.status.is_none()
}

/// What has outlets for the gear beside it: a strip, and a UPS with some.
fn is_strip(d: &Device) -> bool {
    let has_outlet = d.interfaces.iter().any(|p| p.name.starts_with("Outlet"));
    let is_ups = d.device_type == DeviceType::Ups && !is_pdu(d) && has_outlet;
    d.rack_id.is_some() && (is_pdu(d) || is_ups) && !is_transfer_switch(d)
}

/// The outlets of the strips in use on a feed in a rack that nothing is in, by the cables and by what
/// Lifelines has on each of them.
fn free(doc: &Document, design: &Design, rack: &Option<Id>, feed: Feed) -> usize {
    let strips = doc.devices.iter().filter(|d| is_strip(d) && is_used(d) && d.rack_id == *rack);
    let strips = strips.filter(|d| feed_of_source(d) == feed);
    let count = |d: &Device| {
        let is_outlet = |p: &&Interface| p.name.starts_with("Outlet");
        let has_cable = |p: &&Interface| {
            let is_it = |r: &PortRef| r.device_id == d.id && r.iface_id == p.id;
            doc.rack_cables.iter().any(|c| is_it(&c.a_end) || is_it(&c.b_end))
        };
        let outlets: Vec<&Interface> = d.interfaces.iter().filter(is_outlet).collect();
        let cabled = outlets.iter().filter(|p| has_cable(p)).count();
        let node = design.net.of(&d.id).unwrap();
        let own = design.net.leads.iter().filter(|l| l.power && l.from == node);
        let own = own.filter_map(|l| design.net.nodes[l.to].device.as_ref());
        let own: Vec<&Id> = own.filter(|to| doc.devices.get(to.as_str()).is_some_and(is_used)).collect();
        let by_hand = |to: &&&Id| doc.plugs.iter().any(|c| c.device_id == ***to);
        let to_it = |to: &Id| {
            let ends = |c: &&RackCable| {
                let ends = [&c.a_end.device_id, &c.b_end.device_id];
                ends.contains(&to) && ends.contains(&&d.id)
            };
            doc.rack_cables.iter().filter(ends).count()
        };
        let mut takers: Vec<&Id> = own.clone();
        takers.sort_unstable();
        takers.dedup();
        let cords = |to: &&&Id| own.iter().filter(|o| *o == *to).count().saturating_sub(to_it(to));
        let undrawn: usize = takers.iter().filter(|t| !by_hand(t)).map(|t| cords(&t)).sum();
        let is_into = |c: &&Plug| c.into_id.as_ref() == Some(&d.id);
        let plugged = doc.plugs.iter().filter(is_into).filter(|c| {
            doc.devices.get(c.device_id.as_str()).is_some_and(|d| is_used(d) && d.rack_id.is_some())
        });
        outlets.len().saturating_sub(cabled + undrawn + plugged.count())
    };
    strips.map(count).sum()
}

/// What is wrong with the sentence for one thing.
fn untrue(doc: &Document, design: &Design, own: &Device, said: &str) -> (&'static str, Option<String>) {
    let rack = &own.rack_id;
    let has_power = |doc: &Document| {
        let design = Design::new(doc);
        !design.is_dark(design.at(&Key::Device(own.id.clone())).unwrap())
    };
    let strips = |feed: Option<Feed>, used: bool| {
        doc.devices.iter().any(|d| {
            is_strip(d)
                && d.rack_id == *rack
                && (!used || is_used(d))
                && feed.is_none_or(|f| feed_of_source(d) == f)
        })
    };
    let feed_in = |t: &str| if t.contains("feed A") { Feed::A } else { Feed::B };
    let more = |feed: Option<Feed>| {
        let mut out = doc.clone();
        for feed in Feed::BOTH.into_iter().filter(|f| feed.is_none_or(|o| o == *f)) {
            let kind = DeviceType::Ups;
            let mut strip = Device::new(kind, 0., 0., doc.layers.at(0).unwrap().id.clone());
            (strip.id, strip.name) = (format!("new {feed}").as_str().into(), format!("new {feed}"));
            (strip.look, strip.rack_id, strip.ru) = (Some("strip".into()), rack.clone(), Some(47));
            strip.power_feed = Some(if feed == Feed::A { PowerFeed::A } else { PowerFeed::B });
            strip.interfaces = (0..24)
                .map(|n| Interface {
                    kind: Some("C13 outlet".into()),
                    ..Interface::new(format!("Outlet {n}"))
                })
                .collect();
            out.devices.insert(strip);
        }
        out
    };
    let is_cured = |doc: &Document, wrong: &str| (!has_power(doc)).then(|| wrong.to_owned());
    let Some(why) = said.strip_prefix("It has no power").and_then(|t| t.strip_suffix('.')) else {
        return ("0 no such sentence", Some("read".into()));
    };
    if why.is_empty() {
        return ("5 no reason", None);
    }
    if why.contains("no outlet on feed") {
        let feed = feed_in(why);
        let left = free(doc, design, rack, feed);
        let wrong = if !strips(Some(feed), true) {
            Some("there is no strip in use on that feed".into())
        } else if left > 0 {
            Some("an outlet is free there".to_owned())
        } else {
            is_cured(&more(Some(feed)), "with more outlets there it has none either")
        };
        return ("1 no outlet on that feed", wrong);
    }
    if why.contains("no outlet is left") {
        let left: usize = Feed::BOTH.into_iter().map(|f| free(doc, design, rack, f)).sum();
        let wrong = if left > 0 {
            Some("an outlet is free".to_owned())
        } else {
            is_cured(&more(None), "with more outlets it has none either")
        };
        return ("2 no outlet at all", wrong);
    }
    if why.contains("no power strip in its rack") {
        let feed = feed_in(why);
        let wrong = if strips(Some(feed), false) {
            Some("there is one".to_owned())
        } else {
            is_cured(&more(Some(feed)), "with one there it has none either")
        };
        return ("3 no strip on that feed", wrong);
    }
    let Some(rest) = why.strip_prefix(", because ") else {
        return ("0 no such sentence", Some("read".into()));
    };
    let state = ["only planned", "out of use", "not in use"].into_iter().find(|s| rest.ends_with(s));
    let Some(state) = state else { return ("0 no such sentence", Some("read".into())) };
    let names = rest.split(" is ").next().unwrap().split(" are ").next().unwrap();
    let named: Vec<Id> = if names.ends_with("power strips") {
        // Which they are is not said, so it is every one in the rack.
        doc.devices.iter().filter(|d| is_strip(d) && !is_used(d)).map(|d| d.id.clone()).collect()
    } else {
        names.split(" and ").map(|n| n.into()).collect()
    };
    let mut out = doc.clone();
    let mut wrong = None;
    for n in &named {
        let Some(d) = doc.devices.get(n.as_str()) else {
            return ("4 not in use", Some("no such thing".into()));
        };
        let is_so = match state {
            "only planned" => d.status == Some(Lifecycle::Planned),
            "out of use" => d.status == Some(Lifecycle::Decommissioned),
            _ => d.status.is_some(),
        };
        if !is_so {
            wrong = Some("it is in another state".to_owned());
        } else if d.device_type != DeviceType::Ups {
            wrong = Some("it gives no power".into());
        } else if d.rack_id != *rack && doc.rack_cables.iter().next().is_none() {
            wrong = Some("it is in another rack".into());
        }
        out.devices.update(n.as_str(), |d| d.status = None);
    }
    ("4 not in use", wrong.or_else(|| is_cured(&out, "once that is in use it has none either")))
}

/// Every sentence about one design, and whether the line for all says of each the same.
fn all_wrong(doc: &Document) -> Vec<(String, Option<String>, String)> {
    // A design that is planned as a whole is told as if it was built.
    let mut built = doc.clone();
    if !doc.devices.iter().any(is_used) {
        for own in doc.devices.ids() {
            built
                .devices
                .update(own.as_str(), |d| d.status = d.status.take().filter(|s| *s != Lifecycle::Planned));
        }
    }
    let doc = &built;
    let design = Design::new(doc);
    let line = design.without_power().unwrap_or_default();
    let mut out = Vec::new();
    let mut reasons = Vec::new();
    for thing in (0..design.things.len()).filter(|t| design.is_dark(*t)) {
        let id = design.things[thing].key.device().unwrap().clone();
        let own = doc.devices.get(id.as_str()).unwrap();
        // Of what is out of use that is said, and it is in the line for all as well.
        if !is_used(own) {
            let of_it = |t: &&str| {
                t.starts_with(&format!("{} ", own.name)) || t.contains(&format!(" and {} have", own.name))
            };
            let own_line =
                line.split_inclusive(". ").find(of_it).and_then(|t| Some(&t[t.find(" no power")?..]));
            let said = own_line.map(|t| {
                format!(
                    "It has {}",
                    t.trim()
                        .replace("for them in their", "for it in its")
                        .replace("in their rack", "in its rack")
                )
            });
            let (kind, wrong) = said.map_or(("not named", None), |said| untrue(doc, &design, own, &said));
            out.push((format!("7 out of use, and in the line, {kind}"), wrong, line.clone()));
            continue;
        }
        let said = design.off_words(thing).unwrap_or_default();
        let (kind, wrong) = untrue(doc, &design, own, &said);
        out.push((kind.to_owned(), wrong, format!("{}: {said} All: {line}", own.name)));
        let why = said.trim_start_matches("It has no power").trim_end_matches('.').to_owned();
        if !reasons.contains(&why) {
            reasons.push(why);
        }
    }
    // What is planned is told as if all that is planned was there.
    let mut later = doc.clone();
    for own in doc.devices.ids() {
        later
            .devices
            .update(own.as_str(), |d| d.status = d.status.take().filter(|s| *s != Lifecycle::Planned));
    }
    let with_it = Design::new(&later);
    for own in doc.devices.iter().filter(|d| d.status == Some(Lifecycle::Planned)) {
        let said = design.off_words(design.at(&Key::Device(own.id.clone())).unwrap()).unwrap_or_default();
        if said.starts_with("It has no power") {
            let (kind, wrong) = untrue(&later, &with_it, own, &said);
            let hand = if doc.plugs.is_empty() { "" } else { " (by hand)" };
            out.push((
                format!("9 planned, {kind}"),
                wrong.map(|w| w + hand),
                format!("{}: {said}", own.name),
            ));
        }
    }
    // Services in use that run once all that is dark has power.
    let mut fed = doc.clone();
    for rack in doc.racks.iter() {
        for feed in ["A", "B"] {
            let mut strip = Device::new(DeviceType::Ups, 0., 0., doc.layers.at(0).unwrap().id.clone());
            strip.id = format!("new {feed} {}", rack.id).as_str().into();
            (strip.look, strip.rack_id, strip.ru) = (Some("strip".into()), Some(rack.id.clone()), Some(47));
            strip.power_feed = Some(if feed == "A" { PowerFeed::A } else { PowerFeed::B });
            strip.interfaces = (0..60)
                .map(|n| Interface {
                    kind: Some("C13 outlet".into()),
                    ..Interface::new(format!("Outlet {n}"))
                })
                .collect();
            fed.devices.insert(strip);
        }
    }
    let after = Design::new(&fed);
    let is_off =
        |design: &Design, s: &Service| design.is_off(design.at(&Key::Service(s.id.clone())).unwrap());
    let because = doc
        .services
        .iter()
        .filter(|s| s.status.is_none() && is_off(&design, s) && !is_off(&after, s))
        .count();
    let number = match line.split(" not run because of that").next() {
        _ if !line.contains("not run because of that") => 0,
        Some(t) if t.ends_with("One service does") => 1,
        Some(t) => t.trim_end_matches(" services do").rsplit(' ').next().unwrap().parse().unwrap(),
        None => 0,
    };
    if number > 0 {
        let wrong = (number != because)
            .then(|| format!("services, {}", if because == 0 { "none does" } else { "another number" }));
        out.push(("8 services".into(), wrong, format!("{line} It is {because}.")));
    }
    let said = line.matches("has no power").count() + line.matches("have no power").count();
    if said != reasons.len() && !out.iter().any(|o| o.0.starts_with('7')) {
        out.push((
            "6 the line".into(),
            Some("another number of reasons".into()),
            format!("{line}, {reasons:?}"),
        ));
    }
    out
}

#[test]
#[ignore = "prints"]
fn print_no_power() {
    let mut dice = Dice(seed());
    let mut all: std::collections::BTreeMap<String, (usize, usize, String)> = Default::default();
    for n in 0..rounds(300) {
        let (p, doc) = some(&mut dice, n);
        for (kind, wrong, line) in all_wrong(&doc) {
            let is_shown = wrong.is_some() || kind.starts_with('5');
            for key in
                [Some(kind.clone()), wrong.map(|w| format!("{kind}: UNTRUE, {w}"))].into_iter().flatten()
            {
                let e = all.entry(key).or_insert((0, usize::MAX, String::new()));
                e.0 += 1;
                let size = doc.devices.len() * 10 + p.plugs.len() + doc.racks.len() * 5;
                if is_shown && size < e.1 {
                    let room = |d: &Device| {
                        let outlets = d.interfaces.iter().filter(|p| p.name.starts_with("Outlet")).count();
                        let rack = d
                            .rack_id
                            .as_ref()
                            .and_then(|r| doc.racks.get(r.as_str()))
                            .map(|r| r.name.to_string());
                        format!("{} {rack:?} {outlets}", d.name)
                    };
                    let rooms: Vec<String> = doc.devices.iter().map(room).collect();
                    (e.1, e.2) = (
                        size,
                        format!("{line}\n   {}\n{rooms:?} cables {}", tell(&p), doc.rack_cables.len()),
                    );
                }
            }
        }
    }
    for (kind, (count, _, what)) in all {
        println!("\n## {count} x {kind}\n   {what}");
    }
}

/// A rack with a strip in use on feed A, and what is in it with a service each: name, feed, state.
fn hand(gear: &[(&str, PowerFeed, Option<Lifecycle>)], outlets: usize) -> Document {
    let mut doc = Document::new("Made up");
    let layer = doc.layers.at(0).unwrap().id.clone();
    let rack = Rack::new("R1", 48);
    let mut ru = 1;
    let mut add = |doc: &mut Document, name: &str, feed: PowerFeed, status, outlets: Option<usize>| {
        let kind = if outlets.is_some() { DeviceType::Ups } else { DeviceType::Server };
        let mut own = Device::new(kind, 0., 0., layer.clone());
        (own.id, own.name, own.status) = (name.into(), name.into(), status);
        (own.rack_id, own.ru, own.power_feed) = (Some(rack.id.clone()), Some(ru), Some(feed));
        own.look = outlets.map(|_| "strip".into());
        own.interfaces = (0..outlets.unwrap_or(0)).map(|n| Interface::new(format!("Outlet {n}"))).collect();
        ru += 4;
        doc.devices.insert(own);
    };
    add(&mut doc, "pdu-01", PowerFeed::A, None, Some(outlets));
    for (name, feed, status) in gear {
        add(&mut doc, name, feed.clone(), status.clone(), None);
        doc.services.insert(Service {
            runs_on: vec![Target::device((*name).into())],
            ..Service::new(format!("on-{name}"))
        });
    }
    doc.racks.insert(rack);
    doc
}

#[test]
fn why_gear_in_use_has_no_power_is_true() {
    let mut dice = Dice(seed());
    let (mut read, mut out) = (0, Vec::new());
    for n in 0..rounds(1500) {
        let (p, doc) = some(&mut dice, n);
        // The racks keep an outlet for a cord that is drawn elsewhere, and for a transfer switch.
        if !doc.plugs.is_empty() || doc.devices.iter().any(is_transfer_switch) {
            continue;
        }
        for (kind, wrong, line) in all_wrong(&doc) {
            if !kind.starts_with(['0', '1', '2', '3', '4', '5', '6']) {
                continue;
            }
            read += 1;
            // Two may wait for two strips, and each is told only one of them.
            let is_more = |w: &String| w.starts_with("once that is in use");
            if let Some(wrong) = wrong.filter(|w| !is_more(w)) {
                out.push(format!("{wrong}: {line} {}", tell(&p)));
            }
        }
    }
    assert!(out.is_empty(), "{}", out.join("\n"));
    assert!(read > 50, "{read}");
}

#[test]
fn the_line_for_no_power_names_and_counts_only_what_it_is_about() {
    let out = Some(Lifecycle::Decommissioned);
    let plan = Some(Lifecycle::Planned);
    use PowerFeed::{A, B};
    let full = [("srv-old", A, out.clone()), ("srv-01", A, None), ("srv-02", A, None)];
    assert_eq!(Design::new(&hand(&full, 2)).without_power(), None);
    let mixed = [("srv-01", A, None), ("srv-02", B, None), ("srv-new", A, plan), ("srv-old", A, out)];
    let said = Design::new(&hand(&mixed, 8)).without_power().unwrap();
    assert!(said.ends_with("One service does not run because of that."), "{said}");
}

/// The gear and the services that the line speaks of, held against what the Plan says of each of them,
/// with much that is planned or out of use.
fn line_differs(doc: &Document) -> (bool, Option<String>) {
    let design = Design::new(doc);
    let line = design.without_power().unwrap_or_default();
    let said = |t: usize| design.off_words(t).unwrap_or_default();
    let is_service = |t: usize| design.things[t].is == nexmap_running::plan::Is::Service;
    let in_use =
        |t: usize| design.node(t).is_some_and(|n| design.net.status[n] == nexmap_running::net::Status::InUse);
    let all = 0..design.things.len();
    let dark: Vec<usize> =
        all.clone().filter(|t| in_use(*t) && said(*t).starts_with("It has no power")).collect();
    let name = |t: usize| design.things[t].name.to_string();
    // Of a service the Plan names what it is off for.
    let is_by = |t: usize| {
        let words = said(t);
        let by = words.strip_prefix("It is off, because ").and_then(|w| w.strip_suffix(" has no power."));
        by.is_some_and(|by| dark.iter().any(|d| name(*d) == by))
    };
    let services = all.filter(|t| is_service(*t) && !design.is_planned(*t) && is_by(*t)).count();
    let told = match line.rsplit_once(" not run because of that.").map(|l| l.0) {
        None => 0,
        Some(t) if t.ends_with("One service does") => 1,
        Some(t) => t.trim_end_matches(" services do").rsplit(' ').next().unwrap().parse().unwrap(),
    };
    // "A has", "A and B have", "A, B and 3 more have"
    let mut listed = 0;
    let mut wrong = Vec::new();
    for who in line.split(" no power").filter_map(|t| {
        let t = t.rsplit(". ").next().unwrap();
        t.strip_suffix(" has").or_else(|| t.strip_suffix(" have"))
    }) {
        let (names, more) = match who.strip_suffix(" more").and_then(|w| w.rsplit_once(" and ")) {
            Some((names, more)) => (names, more.parse().unwrap()),
            None => (who, 0),
        };
        let names: Vec<&str> = names.split(", ").flat_map(|n| n.split(" and ")).collect();
        listed += names.len() + more;
        wrong.extend(names.into_iter().filter(|n| !dark.iter().any(|d| name(*d) == *n)));
    }
    let is_right = listed == dark.len() && wrong.is_empty() && told == services;
    let has_both = !dark.is_empty() && services > 0;
    (has_both, (!is_right).then(|| format!("{line} It is {} things, {services} services", dark.len())))
}

#[test]
fn the_line_for_no_power_is_what_the_plan_says_of_each() {
    let (mut dice, mut seen) = (Dice(seed()), 0);
    for n in 0..rounds(3000) {
        let (p, mut doc) = some(&mut dice, n);
        // Every other thing is planned or out of use, and each server has a service.
        for own in doc.devices.ids().cloned().collect::<Vec<_>>() {
            let status = match dice.roll(6) {
                0 => Some(Lifecycle::Planned),
                1 | 2 => Some(Lifecycle::Decommissioned),
                _ => None,
            };
            doc.devices.update(own.as_str(), |d| d.status = status);
            if !doc.devices.get(own.as_str()).is_some_and(|d| d.device_type == DeviceType::Ups) {
                doc.services.insert(Service {
                    runs_on: vec![Target::device(own.clone())],
                    ..Service::new(format!("on-{own}"))
                });
            }
        }
        let (has_both, wrong) = line_differs(&doc);
        seen += usize::from(has_both);
        assert_eq!(wrong, None, "round {n}: {}", tell(&p));
    }
    assert!(seen > 300, "{seen}");
}

/// What the number and the sentence leave out: strips and UPSes that are open, on which nothing hangs
/// that is told as open or falls for certain.
#[test]
#[ignore = "prints"]
fn print_left_out() {
    use nexmap_running::plan::Is;
    let mut dice = Dice(seed());
    let (mut asks, mut with, mut alone, mut shown) = (0, 0, 0, 0);
    let mut cut_short = 0;
    for n in 0..rounds(300) {
        let (_, p, doc) = open::any(&mut dice, n);
        let design = Design::new(&doc);
        for own in doc.devices.iter() {
            let Some(ask) = Ask::new(&design, &[Key::Device(own.id.clone())]) else { continue };
            let (stop, _) = ask.open(&design);
            if stop.is_empty() {
                continue;
            }
            asks += 1;
            let is_power = |t: usize| matches!(design.things[t].is, Is::Power(_) | Is::Strip(_) | Is::Host);
            let told = stop.iter().any(|o| !is_power(o.0));
            let left: Vec<usize> = stop.iter().map(|o| o.0).filter(|t| is_power(*t)).collect();
            if !told || left.is_empty() {
                continue;
            }
            with += 1;
            let (words, said) = (ask.sentence(&design), ask.open_answer(&design));
            // All below it.
            let lonely = |t: &usize| {
                let mut on = vec![design.node(*t).unwrap()];
                let mut i = 0;
                while i < on.len() {
                    let more: Vec<usize> = design
                        .net
                        .leads
                        .iter()
                        .filter(|l| l.power && l.from == on[i])
                        .map(|l| l.to)
                        .collect();
                    more.into_iter().for_each(|m| {
                        if !on.contains(&m) {
                            on.push(m)
                        }
                    });
                    i += 1;
                }
                let has = |n: &usize| design.thing_of(*n).is_some_and(|t| !is_power(t) && !design.is_off(t));
                let is_open = |n: &usize| stop.iter().any(|o| design.node(o.0) == Some(*n) && !is_power(o.0));
                on.iter().any(has) && !on.iter().any(is_open)
            };
            let lone: Vec<String> =
                left.iter().filter(|t| lonely(t)).map(|t| design.things[*t].name.to_string()).collect();
            if !lone.is_empty() {
                alone += 1;
                if shown < 6 && doc.devices.len() < 8 {
                    shown += 1;
                    println!(
                        "\n{} asked, {lone:?} open and not told, {said:?}\n   {words}\n   {}",
                        own.id,
                        tell(&p)
                    );
                }
            }
        }
        // The foot as it is drawn has all its words.
        if n % 20 == 0 {
            let svg = nexmap_export::onesheet::svg(&doc, &Default::default());
            let text = String::from_utf8_lossy(&svg.bytes).to_string();
            if let Some(at) = text.find("If it stops") {
                let end = text[at..].split("<text").filter(|t| t.contains('…')).count();
                cut_short += usize::from(end > 0);
                if end > 0 && cut_short < 4 {
                    for t in text[at..].split("<text").filter(|t| t.contains('…')).take(3) {
                        println!("cut: {}", &t[..t.len().min(300)]);
                    }
                }
            }
        }
    }
    println!(
        "\n{asks} with something open, {with} leave strips out, {alone} where nothing told hangs on one, cut short {cut_short}"
    );
}

/// The bar over the Plan and the title of its list have the number that the answer has. Where it names
/// only services, they say how many others there are beside them.
#[test]
fn the_plan_has_one_number_for_what_is_not_known() {
    let mut dice = Dice(80);
    let (mut plain, mut mixed, mut strips) = (0, 0, 0);
    for n in 0..rounds(300) {
        let (_, _, doc) = open::any(&mut dice, n);
        let design = Design::new(&doc);
        for own in doc.devices.iter() {
            let Some(ask) = Ask::new(&design, &[Key::Device(own.id.clone())]) else { continue };
            let (number, said) = (ask.open_number(&design), ask.open_said(&design));
            assert_eq!(number.is_some(), said.is_some(), "round {n}: {number:?} {said:?}");
            let (Some(number), Some((count, words))) = (number, said) else { continue };
            let ((stop, cut), all) = (ask.open_things(&design), ask.open(&design));
            strips += usize::from(stop.len() < all.0.len());
            let services = ask.unsure(&design);
            if services > 0 && stop.len() + cut.len() > services {
                let more = stop.len() + cut.len() - services;
                assert!(number.starts_with(&format!("{services} service")), "round {n}: {number}, {words}");
                assert!(number.ends_with(&format!(" and {more} more")), "round {n}: {number}, {words}");
                mixed += 1;
            } else {
                assert_eq!(number, count.to_string(), "round {n}: {words}");
                plain += 1;
            }
        }
    }
    assert!(plain > 50 && mixed > 20 && strips > 20, "{plain} {mixed} {strips}");
}

/// The number of the Plan beside that of the Sheet, and whether the list names just those.
#[test]
#[ignore = "prints"]
fn print_one_number() {
    use nexmap_export::onesheet::{Tolls, read::Facts};
    let mut dice = Dice(seed());
    let mut all: std::collections::BTreeMap<String, (usize, String)> = Default::default();
    for n in 0..rounds(300) {
        let (_, p, doc) = open::any(&mut dice, n);
        let facts = Facts::read(&doc);
        let (design, tolls) = (&facts.design, Tolls::new(&facts));
        for own in doc.devices.iter() {
            let key = Key::Device(own.id.clone());
            let Some(ask) = Ask::new(design, std::slice::from_ref(&key)) else { continue };
            let Some(number) = ask.open_number(design) else { continue };
            let (count, words) = ask.open_answer(design).unwrap();
            let is_mixed = number.contains("more");
            let mut say = |kind: String, more: String| {
                let what = format!("{key:?} {number:?} {count}: {words} {more}\n   {}", tell(&p));
                let e = all.entry(kind).or_insert((0, what.clone()));
                e.0 += 1;
                if what.len() < e.1.len() {
                    e.1 = what;
                }
            };
            say(format!("asked, mixed {is_mixed}"), String::new());
            if !is_mixed && number != count.to_string() {
                say("ANOTHER number in the answer".into(), String::new());
            }
            if let Some(toll) = tolls.all.iter().find(|t| design.things[t.thing].key == key) {
                let same = toll.open == count;
                say(format!("on the sheet, mixed {is_mixed}, same as the answer {same}"), toll.count_words());
            }
            let (stop, cut) = ask.open_things(design);
            let told: std::collections::HashSet<usize> = stop.iter().chain(&cut).map(|o| o.0).collect();
            if told.len() != stop.len() + cut.len() {
                say("one is counted TWICE".into(), String::new());
            }
            let list = ask.unsaid(design);
            let named: std::collections::HashSet<usize> =
                list.iter().flat_map(|u| u.which.iter().copied()).filter(|t| told.contains(t)).collect();
            if named != told {
                say("the list MISSES one that is counted".into(), String::new());
            }
            let extra: Vec<_> = list.iter().filter(|u| !u.which.iter().any(|t| told.contains(t))).collect();
            if !extra.is_empty() {
                let who: Vec<_> = extra.iter().map(|u| (&u.words, &u.which)).collect();
                say("the list has a row of one that is not counted".into(), format!("{who:?}"));
            }
        }
    }
    for (kind, (count, what)) in all {
        println!("\n## {count} x {kind}\n   {what}");
    }
}
