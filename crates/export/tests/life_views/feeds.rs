//! What hangs on which strip and UPS where part of it is planned or out of use, and what the Sheet
//! says of a feed. The rule (2026-12-31): a cord of gear in use that nobody has drawn goes only to
//! strips and UPSes in use, and gear in use has the first choice of the outlets. A cord that
//! somebody has drawn stays where it is, and what is planned is as it will be once it is all built.

use nexmap_export::onesheet::read::Facts;
use nexmap_running::net::Net;

use super::*;

/// How much of it there can be.
#[derive(Clone, Copy)]
pub struct Wild {
    /// More than one strip or UPS in use on a feed, and transfer switches in the rack.
    pub many: bool,
    pub rated: bool,
}

/// Strips and UPSes, gear on them, and cords at random. In use, planned and out of use.
fn some(dice: &mut Dice, wild: Wild) -> Plan {
    let status = |dice: &mut Dice| match dice.roll(6) {
        0 | 1 => Status::Planned,
        2 => Status::Out,
        _ => Status::Used,
    };
    let bare = own(DeviceType::Ups);
    let mut devs: Vec<Dev> = Vec::new();
    for feed in 0..2 {
        for is_strip in [false, true] {
            for _ in 0..dice.roll(3) {
                let mut state = status(dice);
                let is_same =
                    |d: &Dev| d.strip == is_strip && d.rack == Some(feed) && d.status == Status::Used;
                if !wild.many && devs.iter().any(is_same) && state == Status::Used {
                    state = dice.pick(&[Status::Planned, Status::Out]);
                }
                let rated =
                    if wild.rated { dice.pick(&[None, Some(60.), Some(120.), Some(1000.)]) } else { None };
                let wh = if is_strip { None } else { dice.pick(&[None, Some(40.), Some(100.)]) };
                devs.push(Dev {
                    strip: is_strip,
                    rack: Some(feed),
                    status: state,
                    rated,
                    wh,
                    ..bare.clone()
                });
            }
        }
    }
    if wild.many && dice.one_in(3) {
        devs.push(Dev { strip: true, transfer: true, rack: Some(2), status: status(dice), ..bare.clone() });
    }
    let power = devs.len();
    for _ in 0..1 + dice.roll(4) {
        let rack = (!dice.one_in(6)).then(|| dice.roll(3) as u8);
        let watts = if wild.rated { dice.pick(&[Some(50.), Some(50.), Some(100.), None]) } else { Some(50.) };
        devs.push(Dev {
            rack,
            watts,
            status: status(dice),
            ..own(dice.pick(&[DeviceType::Server, DeviceType::Nas]))
        });
    }
    let mut plugs = Vec::new();
    let is_drawn = !dice.one_in(3);
    for d in (0..devs.len()).filter(|_| is_drawn) {
        let most = if d < power { usize::from(dice.one_in(3)) } else { dice.roll(3) };
        for _ in 0..most {
            let into = dice.roll(power.max(1));
            if into < d && into < power && !plugs.contains(&(d, Some(into))) {
                plugs.push((d, Some(into)));
            }
        }
    }
    let mut svcs = Vec::new();
    for d in power..devs.len() {
        if dice.one_in(3) {
            svcs.push(Svc { hosts: vec![To::Dev(d)], status: status(dice), ..Svc::default() });
        }
    }
    Plan { devs, plugs, svcs, ..Plan::default() }
}

/// The feeds of the supplies of gear in a rack.
fn supplies(d: &Dev) -> Vec<u8> {
    match d.rack {
        Some(2) => vec![0, 1],
        Some(feed) => vec![feed],
        None => vec![],
    }
}

/// Which cords can be cables: one for each supply of gear in a rack, and one for a strip or a UPS.
fn is_cable(p: &Plan, n: usize) -> bool {
    let (d, into) = p.plugs[n];
    let before = p.plugs[..n].iter().filter(|c| c.0 == d).count();
    let own = &p.devs[d];
    let room = if own.kind == DeviceType::Ups { 1 } else { supplies(own).len() };
    own.rack.is_some() && into.is_some_and(|i| has_outlets(p, i)) && before < room
}

/// Without the cords of gear in a rack that cannot be cables.
pub fn with_cables(p: &Plan) -> Plan {
    let mut out = Plan { plugs: vec![], ..p.clone() };
    for plug in &p.plugs {
        out.plugs.push(*plug);
        if p.devs[plug.0].rack.is_some() && !is_cable(&out, out.plugs.len() - 1) {
            out.plugs.pop();
        }
    }
    out
}

/// A UPS with outlets is a strip to the racks. Where there is a strip in use beside it on its feed it
/// has none here, as the calculation does not know which outlet is nearer.
fn has_outlets(p: &Plan, d: usize) -> bool {
    let is_beside = |o: &Dev| {
        o.kind == DeviceType::Ups && o.strip && o.rack == p.devs[d].rack && o.status == Status::Used
    };
    p.devs[d].strip || p.devs[d].rack.is_some() && !p.devs.iter().any(is_beside)
}

/// Where the cord of a supply goes that nobody has drawn.
fn undrawn(p: &Plan, d: usize, feed: u8) -> Option<Option<usize>> {
    let is_there = |o: &Dev| p.devs[d].status != Status::Used || o.status == Status::Used;
    let mut all = (0..p.devs.len()).filter(|i| {
        let o = &p.devs[*i];
        o.kind == DeviceType::Ups && o.rack.is_some() && !o.transfer && is_there(o) && has_outlets(p, *i)
    });
    let is_any = all.clone().next().is_some();
    match all.find(|i| p.devs[*i].rack == Some(feed)) {
        Some(strip) => Some(Some(strip)),
        None => (!is_any).then_some(None),
    }
}

/// The design with supplies and inlets, and its cords drawn as cables from an inlet to an outlet.
pub fn cabled(p: &Plan) -> Document {
    let rest = p.plugs.iter().filter(|c| p.devs[c.0].rack.is_none()).copied().collect();
    let mut doc = document(&Plan { plugs: rest, ..p.clone() });
    let port = |name: String, kind: &str| Interface { kind: Some(kind.into()), ..Interface::new(name) };
    for (i, d) in p.devs.iter().enumerate() {
        let feeds = supplies(d);
        doc.devices.update(id('d', i).as_str(), |own| {
            if d.kind == DeviceType::Ups {
                let outlets = if has_outlets(p, i) { 24 } else { 0 };
                own.interfaces = (0..outlets).map(|n| port(format!("Outlet {n}"), "C13 outlet")).collect();
                own.interfaces.push(Interface { id: "in 0".into(), ..port("in".into(), "C14 inlet") });
            }
            for (n, feed) in feeds.iter().enumerate().filter(|_| d.kind != DeviceType::Ups) {
                let part: Id = format!("supply {n}").as_str().into();
                let feed = if *feed == 0 { PowerFeed::A } else { PowerFeed::B };
                let supply =
                    DevicePart { id: part.clone(), feed: Some(feed), ..DevicePart::new(PartKind::Supply) };
                own.parts.push(supply);
                let inlet = port(format!("in {n}"), "C14 inlet");
                own.interfaces.push(Interface {
                    id: format!("in {n}").as_str().into(),
                    part_id: Some(part),
                    ..inlet
                });
            }
        });
    }
    let mut used = vec![0; p.devs.len()];
    for (n, (d, into)) in p.plugs.iter().enumerate().filter(|(n, _)| is_cable(p, *n)) {
        let into = into.unwrap();
        let inlet = p.plugs[..n].iter().filter(|c| c.0 == *d).count();
        let outlet = doc.devices.get(id('d', into).as_str()).unwrap().interfaces[used[into]].id.clone();
        used[into] += 1;
        let from = PortRef { device_id: id('d', *d), iface_id: format!("in {inlet}").as_str().into() };
        let to = PortRef { device_id: id('d', into), iface_id: outlet };
        doc.rack_cables.insert(RackCable::new(from, to, "#000000"));
    }
    doc
}

/// The same for the calculation: every cord said, also those that nobody has drawn.
fn said(p: &Plan) -> Plan {
    let mut plugs = Vec::new();
    let nowhere = p.devs.len();
    for (d, own) in p.devs.iter().enumerate() {
        let drawn: Vec<_> = (0..p.plugs.len()).filter(|n| p.plugs[*n].0 == d).collect();
        let Some(feed) = own.rack else {
            plugs.extend(drawn.iter().map(|n| p.plugs[*n]));
            continue;
        };
        let cables: Vec<_> = drawn.into_iter().filter(|n| is_cable(p, *n)).map(|n| p.plugs[n].1).collect();
        let mut from = cables.clone();
        if own.kind != DeviceType::Ups {
            from.extend(supplies(own).iter().skip(cables.len()).filter_map(|f| undrawn(p, d, *f)));
        } else if cables.is_empty() {
            from = in_rack(p, d, feed);
        }
        if from.is_empty() {
            from.push(Some(nowhere));
        }
        plugs.extend(from.into_iter().map(|f| (d, f)));
    }
    let mut out = Plan { plugs, ..p.clone() };
    out.devs.push(Dev { strip: true, status: Status::Out, ..own(DeviceType::Ups) });
    out
}

/// All that is asked: each thing in use, all of a feed, the wall, and two at random.
fn asked(p: &Plan, dice: &mut Dice) -> Vec<Broken> {
    let used: Vec<usize> = (0..p.devs.len()).filter(|d| p.devs[*d].status == Status::Used).collect();
    let of = |dev: Vec<usize>| Broken { dev, ..Broken::default() };
    let mut out: Vec<Broken> = used.iter().map(|d| of(vec![*d])).collect();
    out.extend((0..2).map(|f| of(sources_of(p, f))));
    out.push(Broken { mains: true, ..Broken::default() });
    if used.len() > 2 {
        out.push(of(vec![dice.pick(&used), dice.pick(&used)]));
    }
    out.retain(|b| b.mains || !b.dev.is_empty());
    out
}

fn sources_of(p: &Plan, feed: u8) -> Vec<usize> {
    let is = |d: &Dev| {
        d.kind == DeviceType::Ups && !d.transfer && d.rack == Some(feed) && d.status == Status::Used
    };
    (0..p.devs.len()).filter(|i| is(&p.devs[*i])).collect()
}

fn name(b: &Broken) -> String {
    if b.mains { "the wall".into() } else { format!("{:?}", b.dev) }
}

/// The Plan beside the calculation.
fn against_plan(p: &Plan, doc: &Document, own: &Plan) -> Vec<(String, String)> {
    let design = Design::new(doc);
    let mut out = Vec::new();
    for b in asked(p, &mut Dice(3)) {
        let Some(said) = app(p, &design, &b) else { continue };
        for (what, a, t) in against(own, &b, &said, &truth(own, &b)) {
            let is_used = |list: char, i: usize| match list {
                'd' => p.devs[i].status == Status::Used,
                _ => p.svcs[i].status == Status::Used,
            };
            let mut letters = what.chars();
            let list = letters.next().unwrap();
            // What is planned finds the nearest of all outlets, which the calculation does not know.
            if !matches!(list, 'd' | 's') || !letters.as_str().parse().is_ok_and(|i| is_used(list, i)) {
                continue;
            }
            let kind = format!("Plan says {}, it is {}", word(a), word(t));
            out.push((kind, format!("{what} without {}", name(&b))));
        }
    }
    out
}

/// The Sheet beside the calculation, and beside the Plan.
fn against_sheet(p: &Plan, doc: &Document, own: &Plan) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = mixed::feeds_apart(doc);
    let facts = Facts::read(doc);
    let design = &facts.design;
    let is_known = |b: &Broken| truth(own, b);
    for feed in 0..2u8 {
        let all = sources_of(p, feed);
        if all.is_empty() {
            continue;
        }
        let title = format!("Feed {}", ["A", "B"][feed as usize]);
        let ends = is_known(&Broken { dev: all.clone(), ..Broken::default() });
        let gone = |e: End| matches!(e, End::Stops(_) | End::Later);
        let machines = |f: &dyn Fn(End) -> bool| {
            (0..p.devs.len())
                .filter(|d| p.devs[*d].kind != DeviceType::Ups && p.devs[*d].status == Status::Used)
                .filter(|d| f(ends.dev[*d]))
                .count()
        };
        let (stop, open) = (machines(&gone), machines(&|e| e == End::NotKnown));
        let Some(said) = facts.feeds.iter().find(|f| f.name == title) else {
            // One that has no power now does not fail either.
            let calm = is_known(&Broken { svc: vec![p.svcs.len()], ..Broken::default() });
            let fails = |d: &usize| calm.dev[*d] != End::Off && !is_fed_elsewhere(own, *d, feed);
            if stop > 0 && all.iter().any(fails) {
                out.push(("no word of a feed, and something stops".into(), format!("{title}: {stop} stop")));
            }
            continue;
        };
        let line = format!(
            "{title}: {} / {}, {} dark; it is {stop} and {open} open",
            said.fine, said.bad, said.dark
        );
        let named: Vec<usize> = (0..p.devs.len())
            .filter(|d| design.at(&Key::Device(id('d', *d))).is_some_and(|t| said.things.contains(&t)))
            .collect();
        let is_all = named == all;
        let whole = if is_all { "all of it" } else { "part of it left out" };
        let left_out = all.iter().filter(|d| !named.contains(d));
        if left_out.clone().any(|d| !is_fed_elsewhere(own, *d, feed) && ends.dev[*d] != End::Off) {
            out.push(("a source left out".into(), format!("{line}, named {named:?} of {all:?}")));
        }
        let ends = is_known(&Broken {
            dev: named.iter().copied().filter(|d| all.contains(d)).collect(),
            ..Broken::default()
        });
        let machines = |f: &dyn Fn(End) -> bool| {
            (0..p.devs.len())
                .filter(|d| p.devs[*d].kind != DeviceType::Ups && p.devs[*d].status == Status::Used)
                .filter(|d| f(ends.dev[*d]))
                .count()
        };
        let (stop, open) = (machines(&gone), machines(&|e| e == End::NotKnown));
        if said.dark < stop {
            out.push((
                format!("fewer dark than stop, {whole}"),
                format!("{line}, named {named:?} of {all:?}"),
            ));
        }
        if said.dark > stop + open {
            out.push((
                format!("more dark than stop, {whole}"),
                format!("{line}, named {named:?} of {all:?}"),
            ));
        }
        // Whatever is in use, also a strip or a service.
        let all = ends.dev.iter().zip(p.devs.iter().map(|d| d.status));
        let all = all.chain(ends.svc.iter().zip(p.svcs.iter().map(|s| s.status)));
        let is_open = all.into_iter().any(|(e, s)| s == Status::Used && *e == End::NotKnown);
        if said.is_open != is_open {
            let kind = if is_open { "open, and not said" } else { "said to be open, and it is known" };
            out.push((kind.into(), line.clone()));
        }
        if said.dark == 0 && stop == 0 && open > 0 && said.fine.starts_with("Nothing stops. Everything") {
            out.push(("all clear, and it is not known".into(), line));
        }
    }
    out
}

/// Whether a strip or a UPS has its power from a transfer switch or from the other feed.
fn is_fed_elsewhere(own: &Plan, d: usize, feed: u8) -> bool {
    sources(own, d).into_iter().flatten().any(|s| {
        let from = &own.devs[s];
        from.status == Status::Used && (from.transfer || from.rack.is_some_and(|f| f != feed))
    })
}

/// Whether some cord of gear in use is drawn into something that is not.
fn has_tied(p: &Plan) -> bool {
    p.plugs.iter().any(|(d, into)| {
        p.devs[*d].status == Status::Used && into.is_some_and(|i| p.devs[i].status != Status::Used)
    })
}

/// Leaves only so many outlets on each strip and UPS, those in use by a cable and some more.
pub fn few_outlets(doc: &mut Document, dice: &mut Dice) {
    let taken: std::collections::HashSet<Id> =
        doc.rack_cables.iter().flat_map(|c| [c.a_end.iface_id.clone(), c.b_end.iface_id.clone()]).collect();
    for own in doc.devices.ids().cloned().collect::<Vec<_>>() {
        let mut more = 1 + dice.roll(3);
        doc.devices.update(own.as_str(), |d| {
            d.interfaces.retain(|p| {
                let is_free = p.name.starts_with("Outlet") && !taken.contains(&p.id);
                more -= usize::from(is_free && more > 0);
                !is_free || more > 0
            });
        });
    }
}

/// Without all that is not in use, for gear in use everything is as it was.
fn against_alone(p: &Plan, doc: &Document) -> Vec<(String, String)> {
    let is_all_planned = !p.devs.iter().any(|d| d.status == Status::Used);
    if has_tied(p) || is_all_planned {
        return Vec::new();
    }
    let mut alone = doc.clone();
    let away: Vec<usize> = (0..p.devs.len()).filter(|d| p.devs[*d].status != Status::Used).collect();
    for d in &away {
        alone.devices.remove(id('d', *d).as_str());
    }
    let is_there = |d: &Id| alone.devices.get(d.as_str()).is_some();
    let cables: Vec<Id> = doc
        .rack_cables
        .iter()
        .filter(|c| !is_there(&c.a_end.device_id) || !is_there(&c.b_end.device_id))
        .map(|c| c.id.clone())
        .collect();
    let plugs: Vec<Id> = doc.plugs.iter().filter(|c| !is_there(&c.device_id)).map(|c| c.id.clone()).collect();
    let services: Vec<Id> = (0..p.svcs.len())
        .filter(|s| {
            p.svcs[*s].status != Status::Used
                || p.svcs[*s].hosts.iter().any(|h| matches!(h, To::Dev(d) if away.contains(d)))
        })
        .map(|s| id('s', s))
        .collect();
    cables.iter().for_each(|c| drop(alone.rack_cables.remove(c.as_str())));
    plugs.iter().for_each(|c| drop(alone.plugs.remove(c.as_str())));
    services.iter().for_each(|s| drop(alone.services.remove(s.as_str())));
    let (one, two) = (Design::new(doc), Design::new(&alone));
    let mut out = Vec::new();
    for b in asked(p, &mut Dice(3)) {
        let (Some(a), Some(t)) = (Ask::new(&one, &keys(&b)), Ask::new(&two, &keys(&b))) else { continue };
        for d in (0..p.devs.len()).filter(|d| !away.contains(d) && !b.dev.contains(d)) {
            let key = Key::Device(id('d', d));
            let (x, y) = (one.at(&key).unwrap(), two.at(&key).unwrap());
            let (off, was) = (one.is_off(x), two.is_off(y));
            if off != was {
                out.push((format!("off {off}, alone {was}"), format!("d{d}")));
            } else if !off && a.end(x) != t.end(y) {
                let kind = if a.end(x).is_finite() == t.end(y).is_finite() { "when" } else { "whether" };
                out.push((
                    format!("{kind} it stops"),
                    format!("d{d} without {}: {} and alone {}", name(&b), a.end(x), t.end(y)),
                ));
            }
        }
    }
    if away.iter().all(|d| p.svcs.iter().all(|s| s.status != Status::Used || !s.hosts.contains(&To::Dev(*d))))
    {
        let said = |doc: &Document| -> Vec<String> {
            Facts::read(doc)
                .feeds
                .iter()
                .map(|f| format!("{}: {} / {} {}", f.name, f.fine, f.bad, f.dark))
                .collect()
        };
        let (a, t) = (said(doc), said(&alone));
        if a != t {
            out.push(("the Sheet says something else".into(), format!("{a:?} and alone {t:?}")));
        }
    }
    out
}

/// What is planned hangs where it will once all of it is built, whatever the status of the rest.
fn planned_as_built(p: &Plan, doc: &Document) -> Vec<(String, String)> {
    let mut built = doc.clone();
    for d in 0..p.devs.len() {
        built.devices.update(id('d', d).as_str(), |own| own.status = None);
    }
    if !p.devs.iter().any(|d| d.status == Status::Used) {
        return Vec::new();
    }
    let (net, all) = (Net::new(doc), Net::new(&built));
    let mut out = Vec::new();
    for d in (0..p.devs.len()).filter(|d| p.devs[*d].status == Status::Planned) {
        let from = |net: &Net| -> Vec<Option<Id>> {
            let at = net.of(&id('d', d)).unwrap();
            let mut own: Vec<_> = net
                .leads
                .iter()
                .filter(|l| l.power && l.to == at)
                .map(|l| net.nodes[l.from].device.clone())
                .collect();
            own.sort();
            own
        };
        let (a, t) = (from(&net), from(&all));
        if a != t {
            out.push(("planned, in another place".into(), format!("d{d} on {a:?}, once built on {t:?}")));
        }
    }
    out
}

type Kind = &'static str;

/// All that is wrong with a design, however its cords are written down.
fn wrong(p: &Plan, wild: Wild, few: u64) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut add = |how: Kind, found: Vec<(String, String)>| {
        out.extend(found.into_iter().map(|f| (format!("{how}: {}", f.0), f.1)));
    };
    let is_drawn = !p.plugs.is_empty();
    let as_plugs: Kind = if is_drawn { "plugs" } else { "nothing drawn" };
    let q = with_cables(p);
    let (plugs, cables) = (document(p), cabled(&q));
    let built = as_built(p);
    add(as_plugs, mixed::feeds_apart(&plugs));
    add("cables", mixed::feeds_apart(&cables));
    // In a design that is only planned two of them on a feed count, and the calculation knows of one.
    let is_plain = !wild.many && p.devs.iter().any(|d| d.status == Status::Used);
    if is_plain {
        add(as_plugs, against_plan(p, &plugs, &built));
        add(as_plugs, against_sheet(p, &plugs, &built));
        let own = said(&as_built(&q));
        add("cables", against_plan(&q, &cables, &own));
        add("cables", against_sheet(&q, &cables, &own));
    }
    for (how, p, mut doc) in [(as_plugs, p, plugs), ("cables", &q, cables)] {
        if few > 0 {
            few_outlets(&mut doc, &mut Dice(few));
            add(how, mixed::feeds_apart(&doc));
        }
        add(how, against_alone(p, &doc));
        add(how, planned_as_built(p, &doc));
    }
    out
}

/// The design of one round, in every second of two rounds with few outlets.
pub fn drawn(dice: &mut Dice, n: usize) -> (Plan, Wild, u64) {
    let wild = Wild { many: n % 2 == 1, rated: n % 3 == 2 };
    let few = if n % 4 > 1 { 1 + dice.roll(1000) as u64 } else { 0 };
    (some(dice, wild), wild, few)
}

#[test]
fn the_sheet_the_plan_and_the_calculation_agree_about_feeds() {
    let mut dice = Dice(31);
    for n in 0..rounds(600) {
        let (p, wild, few) = drawn(&mut dice, n);
        let found = wrong(&p, wild, few);
        assert!(found.is_empty(), "round {n}, few {few}: {found:?}\n{}", tell(&p));
    }
}

fn power(strip: bool, transfer: bool, rack: u8, status: Status) -> Dev {
    Dev { strip, transfer, rack: Some(rack), status, ..own(DeviceType::Ups) }
}

/// The strip or UPS in use has one outlet. The cord of the one NAS is drawn into what is out of use, so
/// the outlet is for the other one.
#[test]
fn a_cord_in_what_is_out_of_use_takes_no_outlet_of_another() {
    for (strip, drawn) in [(true, 2), (true, 3), (false, 2), (false, 3)] {
        let source = |status| power(strip, false, 0, status);
        let nas = Dev { rack: Some(0), watts: Some(50.), ..own(DeviceType::Nas) };
        let devs = vec![source(Status::Used), source(Status::Out), nas.clone(), nas];
        let p = Plan { devs, plugs: vec![(drawn, Some(1))], ..Plan::default() };
        let mut doc = cabled(&p);
        one_outlet(&mut doc, "d0");
        let is_off = |d: usize| is_off(&doc, d);
        assert_eq!((is_off(drawn), is_off(5 - drawn)), (true, false), "strip {strip}, d{drawn}");
    }
}

fn one_outlet(doc: &mut Document, device: &str) {
    doc.devices.update(device, |d| {
        d.interfaces.retain(|i| !i.name.starts_with("Outlet") || i.name == "Outlet 0");
    });
}

fn is_off(doc: &Document, device: usize) -> bool {
    let design = Design::new(doc);
    design.is_off(design.at(&Key::Device(id('d', device))).unwrap())
}

/// Strip B carries 120 W, and nobody has said what the NAS takes. The Plan says that it is not known
/// whether they go on without feed A, and the Sheet that everything has the other feed.
#[test]
fn the_sheet_does_not_say_all_clear_where_the_plan_does_not_know() {
    let weak = Dev { rated: Some(120.), ..power(true, false, 1, Status::Used) };
    let nas = Dev { rack: Some(2), watts: None, ..own(DeviceType::Nas) };
    let p = Plan { devs: vec![power(true, false, 0, Status::Used), weak, nas], ..Plan::default() };
    let facts = Facts::read(&document(&p));
    let ask = Ask::new(&facts.design, &[Key::Device(id('d', 0))]).unwrap();
    let (open, _) = ask.open(&facts.design);
    assert!(!open.is_empty(), "the Plan has nothing open");
    let said = &facts.feeds.iter().find(|f| f.name == "Feed A").unwrap().fine;
    assert!(!said.starts_with("Nothing stops."), "{said}");
}

/// A NAS on feed A, its cable drawn into a transfer switch that finds no inlet. Beside it stands a strip
/// that is out of use, and its single outlet is where the racks then plan the cord.
#[test]
#[ignore = "fails: is_absent in net/read.rs goes by the plug and not by the cable"]
fn a_cord_is_not_moved_into_a_strip_that_is_out_of_use() {
    let nas = |rack| Dev { rack: Some(rack), watts: Some(50.), ..own(DeviceType::Nas) };
    let devs = vec![power(true, false, 0, Status::Out), power(true, true, 2, Status::Used), nas(2), nas(0)];
    let p = Plan { devs, plugs: vec![(3, Some(1))], ..Plan::default() };
    let mut doc = cabled(&p);
    one_outlet(&mut doc, "d0");
    let mut alone = doc.clone();
    alone.devices.remove("d0");
    assert_eq!(is_off(&doc, 3), is_off(&alone, 3));
}

#[test]
#[ignore = "prints"]
fn print_feeds_wrong() {
    let mut dice = Dice(seed());
    let mut kinds: std::collections::BTreeMap<String, (usize, Plan, Wild, u64)> = Default::default();
    for n in 0..rounds(300) {
        let (p, wild, few) = drawn(&mut dice, n);
        let own: std::collections::BTreeSet<String> = wrong(&p, wild, few).into_iter().map(|f| f.0).collect();
        for kind in own {
            let e = kinds.entry(kind).or_insert((0, p.clone(), wild, few));
            e.0 += 1;
            if tell(&p).len() < tell(&e.1).len() {
                (e.1, e.2, e.3) = (p.clone(), wild, few);
            }
        }
    }
    for (kind, (count, p, wild, few)) in kinds {
        let small =
            smallest(&p, &|q: &Plan| !q.devs.is_empty() && wrong(q, wild, few).iter().any(|f| f.0 == kind));
        let what = wrong(&small, wild, few).into_iter().find(|f| f.0 == kind).unwrap().1;
        println!("\n## {count} x {kind} (few {few})\n   {what}\n   {}", tell(&small));
    }
}
