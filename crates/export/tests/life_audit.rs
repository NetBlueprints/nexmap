//! "What stops if…?" beside a plain calculation that shares no code with it.
//!
//! [`Plan`] is a design in its simplest form. [`truth`] works out what stops from the rules of
//! the guide, and the app gets the same design as a document. Where the two differ, the design is
//! made as small as it goes and shown.

#![allow(clippy::unwrap_used)]

use nexmap_model::*;
use nexmap_running::plan::{Ask, Design, Key};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum To {
    Dev(usize),
    Svc(usize),
    Net,
}

#[derive(Clone, Debug)]
struct Dev {
    kind: DeviceType,
    strip: bool,
    wh: f64,
    watts: f64,
    /// In the one rack, on feed A (0), B (1) or both (2).
    rack: Option<u8>,
}

#[derive(Clone, Debug)]
struct Want {
    any: Vec<To>,
    least: usize,
    optional: bool,
}

#[derive(Clone, Debug)]
struct Svc {
    hosts: Vec<To>,
    needs: Vec<Want>,
}

#[derive(Clone, Debug)]
struct Who {
    at: Vec<usize>,
    needs: Vec<Want>,
}

#[derive(Clone, Debug, Default)]
struct Plan {
    devs: Vec<Dev>,
    /// The two ends, and whether it says that it carries power.
    links: Vec<(usize, usize, bool)>,
    plugs: Vec<(usize, Option<usize>)>,
    svcs: Vec<Svc>,
    who: Vec<Who>,
}

/// Points at which the guide says less than the code has to know, or something else than it does.
/// With all of them off the plain calculation follows the app.
#[derive(Clone, Copy, Debug, Default)]
struct Rules {
    /// Whoever is nowhere in particular and needs the internet misses it when every line is out.
    line_for_unplaced: bool,
    /// The same for something that runs on the internet.
    online_for_unplaced: bool,
    /// Whoever needs the internet over a way that is not drawn misses it when every line is out.
    line_undrawn: bool,
    /// Somebody at two devices goes on when any one of them reaches what they need.
    any_seat: bool,
    /// The second of two that will do counts also when the way to it is not drawn.
    spare_undrawn: bool,
    /// Something fed over two network cables goes on with either.
    any_poe: bool,
    /// Something that runs on the internet first and on a machine second is on the internet.
    online_first: bool,
    /// Whoever moves to another machine when the power goes has moved before anybody asks what
    /// it reaches. The app lets power and network fail step by step, and a service that is still
    /// where it was for one step is lost for good.
    power_first: bool,
}

const fn all_rules() -> Rules {
    Rules {
        line_for_unplaced: true,
        online_for_unplaced: true,
        line_undrawn: true,
        any_seat: true,
        spare_undrawn: true,
        any_poe: true,
        online_first: true,
        power_first: true,
    }
}

const NEVER: f64 = f64::INFINITY;

fn no_plug(kind: &DeviceType) -> bool {
    matches!(kind, DeviceType::Laptop | DeviceType::Mobile | DeviceType::Vm)
}

fn is_ups(d: &Dev) -> bool {
    d.kind == DeviceType::Ups && !d.strip
}

#[derive(Clone, PartialEq, Debug)]
struct Now {
    dev: Vec<bool>,
    svc: Vec<bool>,
    who: Vec<bool>,
}

#[derive(Clone, Default)]
struct Broken {
    mains: bool,
    /// The question is about the internet as a whole.
    net: bool,
    dev: Vec<usize>,
    svc: Vec<usize>,
}

/// Everything that a device is fed by: `None` is the wall. Any one of them is enough.
fn sources(p: &Plan, d: usize, rules: Rules) -> Vec<Option<usize>> {
    let own = &p.devs[d];
    let said: Vec<Option<usize>> = p.plugs.iter().filter(|(w, _)| *w == d).map(|(_, i)| *i).collect();
    if !said.is_empty() {
        return said;
    }
    if let Some(feed) = own.rack {
        let on = |strip: bool, f: u8| -> Vec<usize> {
            let is = |i: &usize| {
                let o = &p.devs[*i];
                o.kind == DeviceType::Ups && o.strip == strip && o.rack == Some(f)
            };
            (0..p.devs.len()).filter(is).collect()
        };
        if is_ups(own) {
            return vec![None];
        }
        if own.strip {
            let ups = on(false, feed);
            return if ups.is_empty() { vec![None] } else { ups.into_iter().map(Some).collect() };
        }
        let any_strip = !on(true, 0).is_empty() || !on(true, 1).is_empty();
        let mut out = Vec::new();
        for f in (0..2).filter(|f| feed == 2 || feed == *f) {
            match (on(true, f).first(), on(false, f).first()) {
                (Some(s), _) => out.push(Some(*s)),
                // There are strips, and none on this feed: no outlet.
                (None, _) if any_strip => {}
                (None, Some(u)) => out.push(Some(*u)),
                (None, None) => out.push(None),
            }
        }
        return out;
    }
    use DeviceType::{AccessPoint, Camera, Firewall, Router, Switch};
    let mut out = Vec::new();
    for (a, b, poe) in &p.links {
        for (from, to) in [(*a, *b), (*b, *a)] {
            if to != d || from == d {
                continue;
            }
            let gives = matches!(p.devs[from].kind, Switch | Router | Firewall);
            let usual = matches!(own.kind, AccessPoint | Camera) && p.devs[from].kind == Switch;
            if usual || (*poe && gives && !matches!(own.kind, Switch | Router | Firewall)) {
                out.push(Some(from));
            }
        }
    }
    if out.is_empty() {
        out.push(None);
    }
    if !rules.any_poe {
        out.truncate(1);
    }
    out
}

/// What each device can be reached from, by a number they share.
fn groups(p: &Plan, up: &[bool]) -> Vec<usize> {
    let mut g: Vec<usize> = (0..p.devs.len()).collect();
    loop {
        let mut same = true;
        for (a, b, _) in &p.links {
            if up[*a] && up[*b] && g[*a] != g[*b] {
                let low = g[*a].min(g[*b]);
                (g[*a], g[*b], same) = (low, low, false);
            }
        }
        if same {
            return g;
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Dev(usize),
    Net,
    Unknown,
}

fn place(p: &Plan, s: usize, now: &Now, rules: Rules) -> Place {
    if p.svcs[s].hosts.is_empty() {
        return Place::Unknown;
    }
    if rules.online_first && p.svcs[s].hosts[0] == To::Net {
        return Place::Net;
    }
    for h in &p.svcs[s].hosts {
        match h {
            To::Dev(d) if now.dev[*d] => return Place::Dev(*d),
            To::Svc(o) if now.svc[*o] => return place(p, *o, now, rules),
            _ => {}
        }
    }
    if p.svcs[s].hosts.contains(&To::Net) { Place::Net } else { Place::Unknown }
}

struct World<'a> {
    p: &'a Plan,
    rules: Rules,
    lines: Vec<usize>,
    rest: Now,
    rest_g: Vec<usize>,
}

impl World<'_> {
    fn any_line(&self, now: &Now) -> bool {
        self.lines.iter().any(|l| now.dev[*l])
    }

    fn joined(&self, a: Place, b: Place, now: &Now, g: &[usize]) -> bool {
        match (a, b) {
            (Place::Unknown, _) | (_, Place::Unknown) => true,
            (Place::Net, Place::Net) => true,
            (Place::Dev(a), Place::Dev(b)) => g[a] == g[b],
            (Place::Dev(d), Place::Net) | (Place::Net, Place::Dev(d)) => {
                self.lines.iter().any(|l| now.dev[*l] && g[*l] == g[d])
            }
        }
    }

    /// Whether something needed is there and reached from a place.
    fn met(&self, from: Place, to: To, now: &Now, g: &[usize]) -> bool {
        let r = self.rules;
        let (up, at) = match to {
            To::Dev(d) => (now.dev[d], Place::Dev(d)),
            To::Svc(s) => (now.svc[s], place(self.p, s, now, self.rules)),
            To::Net if self.lines.is_empty() => return false,
            To::Net => (true, Place::Net),
        };
        if !up {
            return false;
        }
        if from == Place::Unknown && at == Place::Net {
            let counts = if to == To::Net { r.line_for_unplaced } else { r.online_for_unplaced };
            return !counts || self.lines.is_empty() || self.any_line(now);
        }
        self.joined(from, at, now, g)
    }

    fn has(&self, rest_from: Place, from: &[Place], want: &Want, now: &Now, g: &[usize]) -> bool {
        if want.optional {
            return true;
        }
        let r = self.rules;
        let there = |to: &To| self.met(rest_from, *to, &self.rest, &self.rest_g);
        let known: Vec<To> = want.any.iter().copied().filter(there).collect();
        // Not drawn: it has to work, and no more is known.
        let apart = |to: &To| match to {
            To::Dev(d) => now.dev[*d],
            To::Svc(s) => now.svc[*s],
            To::Net => self.any_line(now),
        };
        let undrawn: Vec<To> = want
            .any
            .iter()
            .copied()
            .filter(|t| !there(t))
            .filter(|t| *t != To::Net || (r.line_undrawn && !self.lines.is_empty()))
            .collect();
        let use_undrawn = known.is_empty() || r.spare_undrawn;
        let count = known.len() + if use_undrawn { undrawn.len() } else { 0 };
        let least = want.least.max(1).min(count);
        from.iter().any(|from| {
            let ok = known.iter().filter(|t| self.met(*from, **t, now, g)).count();
            let more = if use_undrawn { undrawn.iter().filter(|t| apart(t)).count() } else { 0 };
            ok + more >= least
        })
    }
}

/// Lets it all settle: from everything that works, whatever misses something goes.
fn settle(w: &World, broken: &Broken, empty: &[bool]) -> Now {
    let p = w.p;
    let mut now =
        Now { dev: vec![true; p.devs.len()], svc: vec![true; p.svcs.len()], who: vec![true; p.who.len()] };
    // The wall is a step of its own for the app: what hangs on it goes one step later.
    let mut wall = w.rules.power_first && broken.mains;
    let mut power_only = w.rules.power_first;
    loop {
        let g = groups(p, &now.dev);
        let mut next = now.clone();
        let late = std::mem::replace(&mut wall, broken.mains);
        for (i, d) in p.devs.iter().enumerate() {
            let fed = || sources(p, i, w.rules).iter().any(|s| s.map_or(!late, |s| now.dev[s]));
            let ok = !broken.dev.contains(&i)
                && (d.kind == DeviceType::Isp || no_plug(&d.kind) || (is_ups(d) && !empty[i]) || fed());
            next.dev[i] = now.dev[i] && ok;
        }
        if power_only {
            power_only = next != now;
            now = next;
            continue;
        }
        for (i, s) in p.svcs.iter().enumerate() {
            let hosted = s.hosts.is_empty()
                || s.hosts.iter().any(|h| match h {
                    To::Dev(d) => now.dev[*d],
                    To::Svc(o) => now.svc[*o],
                    To::Net => true,
                });
            let at = place(p, i, &now, w.rules);
            let rest = place(p, i, &w.rest, w.rules);
            let ok =
                hosted && !broken.svc.contains(&i) && s.needs.iter().all(|n| w.has(rest, &[at], n, &now, &g));
            next.svc[i] = now.svc[i] && ok;
        }
        for (i, who) in p.who.iter().enumerate() {
            let seats: Vec<usize> = who.at.iter().copied().filter(|d| now.dev[*d]).collect();
            let hosted = who.at.is_empty() || !seats.is_empty();
            let mut from: Vec<Place> = seats.into_iter().map(Place::Dev).collect();
            if from.is_empty() {
                from.push(Place::Unknown);
            }
            if !w.rules.any_seat {
                from.truncate(1);
            }
            let rest = who.at.first().map_or(Place::Unknown, |d| Place::Dev(*d));
            next.who[i] = now.who[i] && hosted && who.needs.iter().all(|n| w.has(rest, &from, n, &now, &g));
        }
        if next == now && late == wall {
            return now;
        }
        now = next;
    }
}

/// The watts that each battery gives, shared by the live cords of each device.
fn battery_loads(p: &Plan, now: &Now, broken: &Broken, rules: Rules) -> Vec<f64> {
    fn give(p: &Plan, d: usize, w: f64, now: &Now, broken: &Broken, rules: Rules, out: &mut Vec<f64>) {
        out[d] += w;
        let live: Vec<Option<usize>> =
            sources(p, d, rules).into_iter().filter(|s| s.map_or(!broken.mains, |s| now.dev[s])).collect();
        for s in live.iter().flatten() {
            give(p, *s, w / live.len() as f64, now, broken, rules, out);
        }
    }
    let mut out = vec![0.; p.devs.len()];
    for (i, d) in p.devs.iter().enumerate() {
        if now.dev[i] && d.kind != DeviceType::Ups && d.kind != DeviceType::Isp && d.watts > 0. {
            give(p, i, d.watts, now, broken, rules, &mut out);
        }
    }
    out
}

struct Ends {
    dev: Vec<f64>,
    svc: Vec<f64>,
    who: Vec<f64>,
}

fn truth(p: &Plan, broken: &Broken, rules: Rules) -> Ends {
    let lines: Vec<usize> = (0..p.devs.len()).filter(|i| p.devs[*i].kind == DeviceType::Isp).collect();
    let mut broken = broken.clone();
    if broken.net {
        broken.dev.extend(&lines);
        broken.svc.extend((0..p.svcs.len()).filter(|s| p.svcs[*s].hosts.first() == Some(&To::Net)));
    }
    let all =
        Now { dev: vec![true; p.devs.len()], svc: vec![true; p.svcs.len()], who: vec![true; p.who.len()] };
    let rest_g = groups(p, &all.dev);
    let w = World { p, rules, lines, rest: all, rest_g };
    let mut held: Vec<f64> = p.devs.iter().map(|d| if is_ups(d) { d.wh } else { 0. }).collect();
    let mut empty = vec![false; p.devs.len()];
    let calm = settle(&w, &Broken::default(), &empty);
    let mut ends = Ends {
        dev: vec![NEVER; p.devs.len()],
        svc: vec![NEVER; p.svcs.len()],
        who: vec![NEVER; p.who.len()],
    };
    let mut clock = 0.;
    loop {
        let now = settle(&w, &broken, &empty);
        for (was, end, up) in [
            (&calm.dev, &mut ends.dev, &now.dev),
            (&calm.svc, &mut ends.svc, &now.svc),
            (&calm.who, &mut ends.who, &now.who),
        ] {
            for i in 0..up.len() {
                if was[i] && !up[i] && end[i] == NEVER {
                    end[i] = clock;
                }
            }
        }
        let loads = battery_loads(p, &now, &broken, rules);
        let on = |u: usize| {
            is_ups(&p.devs[u])
                && now.dev[u]
                && loads[u] > 0.
                && !sources(p, u, rules).iter().any(|s| s.map_or(!broken.mains, |s| now.dev[s]))
        };
        let used: Vec<usize> = (0..p.devs.len()).filter(|u| on(*u)).collect();
        let Some(next) = used.iter().map(|u| held[*u] / loads[*u] * 60.).reduce(f64::min) else {
            return ends;
        };
        clock += next;
        for u in used {
            held[u] -= loads[u] * next / 60.;
            if held[u] / loads[u] * 60. < 0.1 {
                empty[u] = true;
            }
        }
    }
}

// The same design for the app.

fn did(i: usize) -> Id {
    format!("d{i}").as_str().into()
}

fn sid(i: usize) -> Id {
    format!("s{i}").as_str().into()
}

fn pid(i: usize) -> Id {
    format!("p{i}").as_str().into()
}

fn target(to: To) -> Target {
    match to {
        To::Dev(d) => Target::device(did(d)),
        To::Svc(s) => Target::service(sid(s)),
        To::Net => Target::internet(),
    }
}

fn document(p: &Plan) -> Document {
    let mut doc = Document::new("Made up");
    let layer = doc.layers.at(0).unwrap().id.clone();
    let racked = p.devs.iter().any(|d| d.rack.is_some());
    let rack = Rack::new("R1", 48);
    let rack_id = rack.id.clone();
    if racked {
        doc.racks.insert(rack);
    }
    let mut ru = 1;
    for (i, d) in p.devs.iter().enumerate() {
        let mut own = Device::new(d.kind.clone(), 0., 0., layer.clone());
        own.id = did(i);
        own.name = format!("d{i}");
        own.watts = Some(d.watts);
        if is_ups(d) {
            own.battery_wh = Some(d.wh);
            own.watts = None;
        }
        if d.strip {
            own.look = Some("strip".into());
        }
        if let Some(feed) = d.rack {
            own.rack_id = Some(rack_id.clone());
            own.ru = Some(ru);
            ru += own.ru_span.unwrap_or(1).max(3);
            own.power_feed = Some([PowerFeed::A, PowerFeed::B, PowerFeed::Both][feed as usize].clone());
            if d.strip {
                own.interfaces = (0..24).map(|n| Interface::new(format!("Outlet {n}"))).collect();
            }
        }
        doc.devices.insert(own);
    }
    for (n, (a, b, poe)) in p.links.iter().enumerate() {
        let mut link = Link::new(did(*a), did(*b), layer.clone());
        link.id = format!("l{n}").as_str().into();
        if *poe {
            link.poe = Some(true);
        }
        doc.links.insert(link);
    }
    for (n, (d, into)) in p.plugs.iter().enumerate() {
        let mut plug = Plug::new(did(*d), into.map(did));
        plug.id = format!("c{n}").as_str().into();
        doc.plugs.insert(plug);
    }
    let needs = |all: &[Want]| -> Vec<Need> {
        all.iter()
            .map(|w| Need {
                at_least: (w.least > 1).then_some(w.least as u32),
                optional: w.optional.then_some(true),
                ..Need::new(w.any.iter().map(|t| target(*t)))
            })
            .collect()
    };
    for (i, s) in p.svcs.iter().enumerate() {
        doc.services.insert(Service {
            id: sid(i),
            runs_on: s.hosts.iter().map(|t| target(*t)).collect(),
            needs: needs(&s.needs),
            ..Service::new(format!("s{i}"))
        });
    }
    for (i, w) in p.who.iter().enumerate() {
        doc.people.insert(Person {
            id: pid(i),
            devices: w.at.iter().map(|d| did(*d)).collect(),
            needs: needs(&w.needs),
            ..Person::new(format!("p{i}"), PersonKind::Person)
        });
    }
    doc
}

fn keys(broken: &Broken) -> Vec<Key> {
    let mut out = Vec::new();
    if broken.mains {
        out.push(Key::Mains);
    }
    if broken.net {
        out.push(Key::Internet);
    }
    out.extend(broken.dev.iter().map(|d| Key::Device(did(*d))));
    out.extend(broken.svc.iter().map(|s| Key::Service(sid(*s))));
    out
}

/// What the app says of the same question.
fn app(p: &Plan, design: &Design, broken: &Broken) -> Option<Ends> {
    let ask = Ask::whole(design, &keys(broken))?;
    let end = |key: Key| design.at(&key).map_or(NEVER, |i| f64::from(ask.end(i)));
    Some(Ends {
        dev: (0..p.devs.len()).map(|i| end(Key::Device(did(i)))).collect(),
        svc: (0..p.svcs.len()).map(|i| end(Key::Service(sid(i)))).collect(),
        who: (0..p.who.len()).map(|i| end(Key::Person(pid(i)))).collect(),
    })
}

fn is_same(a: f64, b: f64) -> bool {
    a == b || (a.is_finite() && b.is_finite() && (a - b).abs() < 0.2 + 0.01 * a.abs().max(b.abs()))
}

/// The first difference in words. What was asked about is not compared.
fn differs(p: &Plan, broken: &Broken, rules: Rules) -> Option<String> {
    let design = Design::new(&document(p));
    let said = app(p, &design, broken)?;
    let own = truth(p, broken, rules);
    let net = broken.net;
    let skip_s = |i: usize| broken.svc.contains(&i) || net && p.svcs[i].hosts.first() == Some(&To::Net);
    let skip_d = |i: usize| broken.dev.contains(&i) || net && p.devs[i].kind == DeviceType::Isp;
    let row = |what: &str, a: &[f64], b: &[f64], skip: &dyn Fn(usize) -> bool| {
        (0..a.len())
            .find(|i| !skip(*i) && !is_same(a[*i], b[*i]))
            .map(|i| format!("{what}{i}: the app says {}, plainly {}", a[i], b[i]))
    };
    row("d", &said.dev, &own.dev, &skip_d)
        .or_else(|| row("s", &said.svc, &own.svc, &skip_s))
        .or_else(|| row("p", &said.who, &own.who, &|_| false))
}

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) % sides.max(1) as u64) as usize
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.roll(n) == 0
    }

    fn pick<T: Clone>(&mut self, all: &[T]) -> T {
        all[self.roll(all.len())].clone()
    }
}

fn wants(dice: &mut Dice, all: &[To]) -> Vec<Want> {
    (0..dice.roll(3))
        .map(|_| {
            let mut any: Vec<To> = Vec::new();
            for _ in 0..1 + dice.roll(3) {
                let one = dice.pick(all);
                if !any.contains(&one) {
                    any.push(one);
                }
            }
            let least = if any.len() > 1 && dice.one_in(3) { 2 } else { 1 };
            Want { any, least, optional: dice.one_in(6) }
        })
        .collect()
}

fn random(dice: &mut Dice) -> Plan {
    use DeviceType::*;
    let mut p = Plan::default();
    let racked = dice.one_in(3);
    let kinds =
        [Server, Server, Switch, Switch, Router, Isp, AccessPoint, Laptop, EndUser, Nas, Ups, Ups, Firewall];
    for _ in 0..3 + dice.roll(8) {
        let kind = dice.pick(&kinds);
        let strip = kind == Ups && dice.one_in(2);
        let mut rack = None;
        if racked && matches!(kind, Server | Switch | Nas | Ups | Router) && !dice.one_in(4) {
            let feed = if kind == Ups { dice.roll(2) } else { dice.roll(3) } as u8;
            let there =
                |p: &Plan| p.devs.iter().any(|d| d.kind == Ups && d.strip == strip && d.rack == Some(feed));
            // One strip and one UPS for each feed, so that it is plain which one it is.
            rack = (kind != Ups || !there(&p)).then_some(feed);
        }
        let watts = if kind == Ups || kind == Isp { 0. } else { [10., 50., 200.][dice.roll(3)] };
        p.devs.push(Dev { kind, strip, wh: [40., 100., 333.][dice.roll(3)], watts, rack });
    }
    let n = p.devs.len();
    let can = |d: &Dev| d.kind != Ups;
    for _ in 0..dice.roll(2 * n) {
        let (a, b) = (dice.roll(n), dice.roll(n));
        if a != b
            && can(&p.devs[a])
            && can(&p.devs[b])
            && !p.links.iter().any(|l| (l.0, l.1) == (a, b) || (l.0, l.1) == (b, a))
        {
            p.links.push((a, b, dice.one_in(8)));
        }
    }
    // Into something earlier only, so that nothing goes round.
    for d in 1..n {
        if p.devs[d].kind == Isp || p.devs[d].rack.is_some() || dice.one_in(2) {
            continue;
        }
        for _ in 0..1 + dice.roll(2) {
            let into = dice.roll(d);
            let into = (p.devs[into].kind == Ups).then_some(into);
            if !p.plugs.contains(&(d, into)) {
                p.plugs.push((d, into));
            }
        }
    }
    let count = dice.roll(8);
    let mut all: Vec<To> = (0..n).filter(|d| can(&p.devs[*d])).map(To::Dev).collect();
    all.extend((0..count).map(To::Svc));
    all.extend([To::Net, To::Net]);
    for i in 0..count {
        let mut hosts = Vec::new();
        for _ in 0..[0, 1, 1, 1, 1, 2][dice.roll(6)] {
            let one = match dice.roll(5) {
                0 => To::Net,
                1 if i > 0 => To::Svc(dice.roll(i)),
                _ => dice.pick(&all[..all.len().min(n)]),
            };
            if !hosts.contains(&one) && one != To::Svc(i) && !matches!(one, To::Svc(o) if o >= i) {
                hosts.push(one);
            }
        }
        let mut needs = wants(dice, &all);
        needs.iter_mut().for_each(|w| w.any.retain(|t| *t != To::Svc(i)));
        needs.retain(|w| !w.any.is_empty());
        p.svcs.push(Svc { hosts, needs });
    }
    for _ in 0..dice.roll(4) {
        let mut at = Vec::new();
        for _ in 0..dice.roll(3) {
            let d = dice.roll(n);
            if can(&p.devs[d]) && !at.contains(&d) {
                at.push(d);
            }
        }
        p.who.push(Who { at, needs: wants(dice, &all) });
    }
    p
}

/// All the ways to make a design a little smaller.
fn smaller(p: &Plan) -> Vec<Plan> {
    let mut out = Vec::new();
    let fix = |t: &To, gone: To| -> Option<To> {
        match (*t, gone) {
            (t, g) if t == g => None,
            (To::Dev(a), To::Dev(g)) if a > g => Some(To::Dev(a - 1)),
            (To::Svc(a), To::Svc(g)) if a > g => Some(To::Svc(a - 1)),
            (t, _) => Some(t),
        }
    };
    let strip = |p: &mut Plan, gone: To| {
        let mend = |needs: &mut Vec<Want>| {
            for w in needs.iter_mut() {
                w.any = w.any.iter().filter_map(|t| fix(t, gone)).collect();
                w.least = w.least.min(w.any.len());
            }
            needs.retain(|w| !w.any.is_empty());
        };
        for s in &mut p.svcs {
            s.hosts = s.hosts.iter().filter_map(|t| fix(t, gone)).collect();
            mend(&mut s.needs);
        }
        p.who.iter_mut().for_each(|w| mend(&mut w.needs));
    };
    for d in 0..p.devs.len() {
        let mut q = p.clone();
        q.devs.remove(d);
        let to = |x: usize| if x > d { x - 1 } else { x };
        q.links.retain(|l| l.0 != d && l.1 != d);
        q.links.iter_mut().for_each(|l| (l.0, l.1) = (to(l.0), to(l.1)));
        q.plugs.retain(|c| c.0 != d && c.1 != Some(d));
        q.plugs.iter_mut().for_each(|c| *c = (to(c.0), c.1.map(to)));
        q.who.iter_mut().for_each(|w| w.at = w.at.iter().filter(|x| **x != d).map(|x| to(*x)).collect());
        strip(&mut q, To::Dev(d));
        out.push(q);
    }
    for s in 0..p.svcs.len() {
        let mut q = p.clone();
        q.svcs.remove(s);
        strip(&mut q, To::Svc(s));
        out.push(q);
    }
    for i in 0..p.who.len() {
        let mut q = p.clone();
        q.who.remove(i);
        out.push(q);
    }
    for i in 0..p.links.len() {
        let mut q = p.clone();
        q.links.remove(i);
        out.push(q);
    }
    for i in 0..p.plugs.len() {
        let mut q = p.clone();
        q.plugs.remove(i);
        out.push(q);
    }
    for i in 0..p.svcs.len() {
        for h in 0..p.svcs[i].hosts.len() {
            let mut q = p.clone();
            q.svcs[i].hosts.remove(h);
            out.push(q);
        }
        for n in 0..p.svcs[i].needs.len() {
            let mut q = p.clone();
            q.svcs[i].needs.remove(n);
            out.push(q);
            for a in 0..p.svcs[i].needs[n].any.len().saturating_sub(1) {
                let mut q = p.clone();
                q.svcs[i].needs[n].any.remove(a);
                out.push(q);
            }
        }
    }
    for i in 0..p.who.len() {
        for h in 0..p.who[i].at.len() {
            let mut q = p.clone();
            q.who[i].at.remove(h);
            out.push(q);
        }
        for n in 0..p.who[i].needs.len() {
            let mut q = p.clone();
            q.who[i].needs.remove(n);
            out.push(q);
        }
    }
    out
}

/// Every single thing to ask about, and the mains.
fn questions(p: &Plan, dice: &mut Dice) -> Vec<Broken> {
    let one = |dev: Vec<usize>, svc: Vec<usize>| Broken { dev, svc, ..Broken::default() };
    let mut out = vec![Broken { mains: true, ..Broken::default() }];
    let online = p.svcs.iter().any(|s| s.hosts.first() == Some(&To::Net))
        || p.svcs
            .iter()
            .flat_map(|s| &s.needs)
            .chain(p.who.iter().flat_map(|w| &w.needs))
            .any(|w| w.any.contains(&To::Net));
    if online {
        out.push(Broken { net: true, ..Broken::default() });
    }
    out.extend((0..p.devs.len()).map(|d| one(vec![d], vec![])));
    out.extend((0..p.svcs.len()).map(|s| one(vec![], vec![s])));
    let (a, b) = (dice.roll(p.devs.len()), dice.roll(p.devs.len()));
    if a != b {
        out.push(one(vec![a, b], vec![]));
    }
    out.push(Broken { mains: true, dev: vec![a], ..Broken::default() });
    out
}

fn shrink(mut p: Plan, rules: Rules, dice: &mut Dice) -> (Plan, Broken, String) {
    let bad = |p: &Plan, dice: &mut Dice| {
        if p.devs.is_empty() {
            return None;
        }
        questions(p, dice).into_iter().find_map(|b| differs(p, &b, rules).map(|w| (b, w)))
    };
    let mut found = None;
    loop {
        match smaller(&p).into_iter().find_map(|q| bad(&q, dice).map(|f| (q, f))) {
            Some((q, f)) => (p, found) = (q, Some(f)),
            None => {
                let (b, w) = found.or_else(|| bad(&p, dice)).unwrap();
                return (p, b, w);
            }
        }
    }
}

fn compare(rules: Rules, rounds: usize, seed: u64) -> (usize, usize, Vec<String>) {
    let mut dice = Dice(seed);
    let (mut asked, mut wrong, mut shown) = (0, 0, Vec::<String>::new());
    for _ in 0..rounds {
        let p = random(&mut dice);
        let mut first = true;
        for b in questions(&p, &mut dice) {
            asked += 1;
            if differs(&p, &b, rules).is_some() {
                wrong += 1;
                if std::mem::take(&mut first) && shown.len() < 6 {
                    let (q, b, why) = shrink(p.clone(), rules, &mut dice);
                    let b = keys(&b);
                    shown.push(format!("{why}\n  asked: {b:?}\n  {q:?}"));
                }
            }
        }
    }
    (asked, wrong, shown)
}

fn rounds(usual: usize) -> usize {
    std::env::var("ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(usual)
}

#[test]
fn the_app_and_a_plain_calculation_say_the_same() {
    let (asked, wrong, shown) = compare(Rules::default(), rounds(400), 0x9e37_79b9_7f4a_7c15);
    println!("{asked} questions, {wrong} differ");
    assert!(wrong == 0, "{wrong} of {asked}\n{}", shown.join("\n"));
}

#[test]
#[ignore = "each of these is a finding of the audit"]
fn where_the_rules_are_open_or_wrong() {
    let off = Rules::default();
    for (name, rules) in [
        ("line_for_unplaced", Rules { line_for_unplaced: true, ..off }),
        ("online_for_unplaced", Rules { online_for_unplaced: true, ..off }),
        ("line_undrawn", Rules { line_undrawn: true, ..off }),
        ("any_seat", Rules { any_seat: true, ..off }),
        ("spare_undrawn", Rules { spare_undrawn: true, ..off }),
        ("any_poe", Rules { any_poe: true, ..off }),
        ("online_first", Rules { online_first: true, ..off }),
        ("power_first", Rules { power_first: true, ..off }),
        ("all", all_rules()),
    ] {
        let (asked, wrong, shown) = compare(rules, rounds(400), 0x1234_5678_9abc_def1);
        println!(
            "== {name}: {wrong} of {asked} differ\n{}",
            shown.iter().take(2).cloned().collect::<Vec<_>>().join("\n")
        );
    }
}

// ---- probes: small designs by hand, printed as every view has them ----

use nexmap_export::onesheet::{read::Facts, stops::Stops};
use nexmap_running::{
    cut::Ways,
    net::{Net, Upset},
    tale::{Mishap, Tale, words},
};

/// A design from a typed list, with ids that are the names.
fn typed(text: &str) -> Document {
    let mut doc = Document::new("Probe");
    let told = nexmap_running::typed::enter(&mut doc, text);
    for t in told.iter().filter(|t| t.unclear.is_some()) {
        println!("   (typed line {}: {:?})", t.line, t.unclear);
    }
    doc
}

fn dev(doc: &Document, name: &str) -> Id {
    doc.devices.iter().find(|d| d.name == name).unwrap_or_else(|| panic!("{name}")).id.clone()
}

fn svc(doc: &Document, name: &str) -> Id {
    doc.services.iter().find(|d| d.name == name).unwrap_or_else(|| panic!("{name}")).id.clone()
}

fn key(doc: &Document, name: &str) -> Key {
    match name {
        "mains" => Key::Mains,
        "internet" => Key::Internet,
        _ if doc.devices.iter().any(|d| d.name == name) => Key::Device(dev(doc, name)),
        _ => Key::Service(svc(doc, name)),
    }
}

/// What the plan, the sheet and the rooms say when this is gone.
fn say(doc: &Document, names: &[&str]) {
    let design = Design::new(doc);
    let keys: Vec<Key> = names.iter().map(|n| key(doc, n)).collect();
    println!("-- without {names:?}");
    let Some(ask) = Ask::whole(&design, &keys) else { return println!("   nothing asked") };
    println!("   plan : {}", ask.sentence(&design));
    let who: u32 = design
        .things
        .iter()
        .enumerate()
        .filter(|(i, _)| ask.notices(*i))
        .map(|(_, t)| if let nexmap_running::plan::Is::People(n) = t.is { n } else { 0 })
        .sum();
    let name = |i: usize| design.things[i].name.to_string();
    println!(
        "          {who} notice; cut {:?}; back {:?}",
        ask.cut.iter().map(|i| name(*i)).collect::<Vec<_>>(),
        ask.back(&design).into_iter().map(name).collect::<Vec<_>>()
    );
    println!(
        "          ends {:?}",
        (0..design.things.len())
            .filter(|i| ask.end(*i).is_finite())
            .map(|i| (name(i), ask.end(i)))
            .collect::<Vec<_>>()
    );
    println!(
        "          batteries {:?}",
        ask.batteries.iter().map(|(i, m)| (name(*i), *m)).collect::<Vec<_>>()
    );
    let facts = Facts::read(doc);
    if let Some(stops) = Stops::new(&facts, &keys) {
        println!("   sheet: {:?}", stops.words(&facts));
    }
    let net = Net::new(doc);
    let nodes = keys.iter().filter_map(|k| match k {
        Key::Mains => Some(0),
        Key::Device(id) => net.of(id),
        Key::Service(id) => net.of_service(id),
        _ => None,
    });
    let nodes: Vec<usize> = nodes.collect();
    if let [one] = nodes.as_slice() {
        let calm = Tale::calm(&net);
        let line = net.nodes[*one].sort == Some(DeviceType::Isp);
        let mishap = if *one == 0 {
            Mishap::Outage
        } else if line {
            Mishap::Digger
        } else {
            Mishap::Coffee(*one)
        };
        let tale = Tale::happen(&net, mishap, 0., &calm).and_cut(&net, &Ways::new(doc));
        println!("   rooms: {:?}", words(&net, &tale, 60.).then);
    }
}

fn person(doc: &mut Document, name: &str, at: &[&str], needs: &[Target]) {
    let devices = at.iter().map(|n| dev(doc, n)).collect();
    doc.people.insert(Person {
        devices,
        needs: needs.iter().map(|t| Need::new([t.clone()])).collect(),
        ..Person::new(name, PersonKind::Person)
    });
}

#[test]
#[ignore = "prints"]
fn probes() {
    println!("\n#1 somebody without a device needs the internet, and one uses online mail");
    let mut d = typed("Internet > Router\nMail: online");
    println!("   services {:?}", d.services.iter().map(|s| (&s.name, &s.runs_on)).collect::<Vec<_>>());
    person(&mut d, "Family", &[], &[Target::internet()]);
    let mail = Target::service(svc(&d, "Mail"));
    person(&mut d, "Office", &[], &[mail]);
    say(&d, &["Internet"]);
    say(&d, &["internet"]);

    println!("\n#2 a service needs the internet and no cable of its machine is drawn");
    let mut d = typed("Internet > Router\nbox: server\n  Sync: service");
    let sync = svc(&d, "Sync");
    d.services.update(sync.as_str(), |s| s.needs = vec![Need::new([Target::internet()])]);
    say(&d, &["Internet"]);

    println!("\n#3 two name servers, the way to the second not drawn, then with neither drawn");
    for links in [
        "core: switch\n  a: server\n    dns-1: service\n  c: server\n    Web: service, needs dns-1 or dns-2\nb: server\n  dns-2: service",
        "a: server\n  dns-1: service\nc: server\n  Web: service, needs dns-1 or dns-2\nb: server\n  dns-2: service",
    ] {
        let d = typed(links);
        println!(
            "   needs {:?}",
            d.services
                .iter()
                .map(|s| (&s.name, s.needs.iter().map(|n| n.any_of.len()).collect::<Vec<_>>()))
                .collect::<Vec<_>>()
        );
        say(&d, &["dns-1"]);
    }

    println!("\n#4 a server that is on a UPS and in the wall: how long the battery lasts");
    let mut d = typed("Router\nbox: server\n  Web: service\nups: UPS\n  box");
    let (bx, ups) = (dev(&d, "box"), dev(&d, "ups"));
    d.devices.update(bx.as_str(), |x| x.watts = Some(200.));
    d.devices.update(ups.as_str(), |x| x.battery_wh = Some(200.));
    d.plugs.insert(Plug::new(bx.clone(), None));
    println!("   plugs {:?}", d.plugs.iter().map(|p| (&p.device_id, &p.into_id)).collect::<Vec<_>>());
    let design = Design::new(&d);
    println!("   plan shows the UPS as {:?}", design.things[design.at(&Key::Device(ups)).unwrap()].is);
    let f = Facts::read(&d);
    println!("   sheet: {}", nexmap_export::onesheet::stops::cut_words(&f, 0));
    say(&d, &["mains"]);

    println!("\n#5 somebody at two devices");
    let mut d = typed(
        "Router\n  core: switch\n    desk: workstation\n    box: server\n      Web: service\n  tablet: laptop",
    );
    let web = Target::service(svc(&d, "Web"));
    person(&mut d, "Sam", &["tablet", "desk"], std::slice::from_ref(&web));
    println!(
        "   links {:?}",
        d.links
            .iter()
            .map(|l| (
                d.devices.get(l.source_id.as_str()).map(|x| x.name.clone()),
                d.devices.get(l.target_id.as_str()).map(|x| x.name.clone())
            ))
            .collect::<Vec<_>>()
    );
    say(&d, &["Router"]);

    println!("\n#6 the order: api needs db over a switch, web needs api; and a NAS without services");
    let d = typed(
        "core: switch\n  one: server\n    db: service\n  two: server\n    api: service, needs db\n  three: server\n    web: service, needs api\n  vault: NAS",
    );
    let mut d = d;
    let (db, vault) = (svc(&d, "db"), dev(&d, "vault"));
    d.services.update(db.as_str(), |s| s.needs = vec![Need::new([Target::device(vault)])]);
    say(&d, &["mains"]);

    println!("\n#7 what is deleted and was needed");
    let mut d =
        typed("core: switch\n  vault: NAS\n  box: server\n    Mine: service\n    Web: service, needs Mine");
    let (web, mine, vault) = (svc(&d, "Web"), svc(&d, "Mine"), dev(&d, "vault"));
    nexmap_running::plan::join(&mut d, &Key::Service(web.clone()), &Key::Device(vault.clone())).unwrap();
    person(&mut d, "Sam", &[], &[Target::service(mine.clone())]);
    let show = |d: &Document| {
        println!(
            "   Web needs {:?}, Sam {:?}; missing {:?}; gaps {:?}",
            d.services
                .get(web.as_str())
                .unwrap()
                .needs
                .iter()
                .map(|n| (n.role.clone(), n.notes.clone(), n.any_of.len()))
                .collect::<Vec<_>>(),
            d.people
                .at(0)
                .unwrap()
                .needs
                .iter()
                .map(|n| (n.role.clone(), n.any_of.len()))
                .collect::<Vec<_>>(),
            Design::new(d).missing(),
            Design::new(d).gaps().iter().map(|g| g.words.clone()).collect::<Vec<_>>()
        )
    };
    show(&d);
    let mut e = d.clone();
    e.remove_services(&[mine].into());
    show(&e);
    let mut e = d.clone();
    e.remove_devices(&[vault].into());
    show(&e);

    println!("\n#8 a move to another machine when the power goes, a strip later than the switch");
    let mut d = typed(
        "Internet > gate\ngate: router\n  core: switch\n    a: server\n  b: server\nups: UPS\n  gate\n  b",
    );
    let strip = {
        let mut s = Device::new(DeviceType::Ups, 0., 0., d.layers.at(0).unwrap().id.clone());
        s.name = "strip".into();
        s.look = Some("strip".into());
        let id = s.id.clone();
        d.devices.insert(s);
        id
    };
    let (a, b) = (dev(&d, "a"), dev(&d, "b"));
    d.plugs.insert(Plug::new(a.clone(), Some(strip.clone())));
    let mut vm = Service::new("Shop");
    vm.runs_on = vec![Target::device(a), Target::device(b)];
    vm.needs = vec![Need::new([Target::internet()])];
    d.services.insert(vm);
    say(&d, &["mains"]);
    say(&d, &["strip"]);
    say(&d, &["core"]);
    say(&d, &["a"]);

    println!("\n#9 two cords: plugged into a UPS again");
    let mut d = typed("box: server\nups: UPS\nups 2: UPS");
    let (bx, u, v) = (dev(&d, "box"), dev(&d, "ups"), dev(&d, "ups 2"));
    d.plugs.insert(Plug::new(bx.clone(), Some(u.clone())));
    d.plugs.insert(Plug::new(bx.clone(), None));
    println!("   before {:?}", d.plugs.iter().map(|p| p.into_id.is_some()).collect::<Vec<_>>());
    println!(
        "   {:?} after {:?}",
        nexmap_running::plan::plug(&mut d, &bx, Some(&v)),
        d.plugs.iter().map(|p| p.into_id.is_some()).collect::<Vec<_>>()
    );

    println!("\n#10 needs one of two, and one of them is gone from the file");
    let mut d = typed("a: server\n  x: service\n  Web: service, needs x");
    let web = svc(&d, "Web");
    d.services.update(web.as_str(), |s| {
        s.needs[0].any_of.push(Target::service("nowhere".into()));
    });
    say(&d, &["x"]);
    println!("   people who need what is not here: {:?}", {
        let mut e = d.clone();
        person(&mut e, "Sam", &[], &[Target::service("nowhere".into())]);
        Design::new(&e).missing()
    });

    println!("\n#11 the second battery in the rooms");
    let mut d = typed("a: server\n  x: service\nb: server\n  y: service\nups 1: UPS\n  a\nups 2: UPS\n  b");
    for (n, wh) in [("ups 1", 50.), ("ups 2", 100.)] {
        let id = dev(&d, n);
        d.devices.update(id.as_str(), |x| x.battery_wh = Some(wh));
    }
    for n in ["a", "b"] {
        let id = dev(&d, n);
        d.devices.update(id.as_str(), |x| x.watts = Some(100.));
    }
    say(&d, &["mains"]);
    let net = Net::new(&d);
    let calm = Tale::calm(&net);
    let mut tale = Tale::happen(&net, Mishap::Outage, 0., &calm);
    println!("   rooms at first: {}", words(&net, &tale, 1.).then);
    let mut clock: f32 = 0.;
    while tale.runs_out(&net, clock).is_none() {
        clock += 0.05;
        if clock > 1000. {
            break;
        }
    }
    tale = tale.runs_out(&net, clock).unwrap();
    println!(
        "   rooms when the first is empty ({} minutes in): {}",
        clock / nexmap_running::tale::MINUTE,
        words(&net, &tale, 0.3).then
    );

    println!("\n#12 data on a share that is not said to be needed, and open through a proxy");
    let mut d = typed(
        "core: switch\n  vault: NAS\n    photos: NFS\n  box: server\n    Caddy: open, 443/tcp\n    Gallery: open through Caddy",
    );
    let (g, ph) = (svc(&d, "Gallery"), svc(&d, "photos"));
    d.services.update(g.as_str(), |s| s.data_on = vec![Target::service(ph)]);
    say(&d, &["vault"]);
    say(&d, &["Caddy"]);
    let _ = Upset::default();
}

fn in_rack(
    doc: &mut Document,
    ru: i32,
    key: &str,
    name: &str,
    feed: Option<PowerFeed>,
    edit: impl FnOnce(&mut Device),
) -> Id {
    use nexmap_rack::{
        catalogue::{gear, rack_kind},
        placement::mount_new,
    };
    let kind = rack_kind("std-24u").unwrap();
    if doc.racks.is_empty() {
        doc.racks.insert(kind.rack("Rack"));
    }
    let rack = doc.racks.at(0).unwrap().id.clone();
    let made = gear(key).unwrap();
    let slot = made.slot(ru, made.span_in(kind.height));
    let id = mount_new(doc, made, rack.as_str(), &slot).unwrap();
    doc.devices.update(id.as_str(), |d| {
        d.name = name.into();
        if let Some(feed) = &feed {
            nexmap_rack::parts::set_feeds(d, feed);
        }
        edit(d);
    });
    id
}

fn racks_say(doc: &Document) {
    use nexmap_rack::{
        Fleet,
        gear::Feed,
        power::{RackPower, leads},
    };
    let fleet = Fleet::new(doc);
    let all = leads(doc);
    for rack in fleet.racks() {
        let p = RackPower::with_leads(rack, fleet.gear_in(rack.id.as_str()), &all);
        let names = |ids: std::collections::BTreeSet<Id>| {
            ids.iter().map(|i| doc.devices.get(i.as_str()).unwrap().name.clone()).collect::<Vec<_>>()
        };
        println!(
            "   racks: dark now {:?}, if A fails {:?}, if B fails {:?}",
            names(p.dark_now()),
            names(p.dark_if(Feed::A)),
            names(p.dark_if(Feed::B))
        );
    }
}

fn cable(doc: &mut Document, a: (&Id, usize), b: (&Id, usize)) {
    let end = |doc: &Document, (d, n): (&Id, usize)| {
        let own = doc.devices.get(d.as_str()).unwrap();
        let ports: Vec<_> =
            own.interfaces.iter().filter(|p| !nexmap_rack::gear::is_power_port(own, p)).collect();
        PortRef { device_id: d.clone(), iface_id: ports[n].id.clone() }
    };
    let (a, b) = (end(doc, a), end(doc, b));
    doc.rack_cables.insert(RackCable::new(a, b, "#2563eb"));
}

#[test]
#[ignore = "prints"]
fn racks() {
    println!("\n#20 cabled in the rack only: the switch goes");
    let mut d = Document::new("Rack");
    let sw = in_rack(&mut d, 14, "sw-48", "Switch", None, |_| {});
    let fw = in_rack(&mut d, 16, "sw-48", "Core", None, |_| {});
    let a = in_rack(&mut d, 10, "server-1u", "Host", None, |_| {});
    let b = in_rack(&mut d, 12, "server-1u", "Other", None, |_| {});
    cable(&mut d, (&sw, 0), (&a, 0));
    cable(&mut d, (&sw, 1), (&b, 0));
    cable(&mut d, (&sw, 2), (&fw, 0));
    println!("   links {} cables {}", d.links.len(), d.rack_cables.len());
    say(&d, &["Switch"]);
    let layer = d.layers.at(0).unwrap().id.clone();
    let mut e = d.clone();
    for (x, y) in [(&sw, &a), (&sw, &b), (&sw, &fw)] {
        e.links.insert(Link::new(x.clone(), y.clone(), layer.clone()));
    }
    println!("   the same with links");
    say(&e, &["Switch"]);

    println!("\n#21 two UPS that carry half each, one feed fails");
    let mut d = Document::new("Rack");
    in_rack(&mut d, 1, "ups-3u", "UPS A", Some(PowerFeed::A), |d| d.rated_watts = Some(1000.));
    in_rack(&mut d, 4, "ups-3u", "UPS B", Some(PowerFeed::B), |d| d.rated_watts = Some(1000.));
    in_rack(&mut d, 8, "pdu-1u", "PDU A", Some(PowerFeed::A), |_| {});
    in_rack(&mut d, 9, "pdu-1u", "PDU B", Some(PowerFeed::B), |_| {});
    for n in 0..4 {
        in_rack(&mut d, 12 + n, "server-1u", &format!("Host {n}"), Some(PowerFeed::Both), |d| {
            d.watts = Some(400.)
        });
    }
    racks_say(&d);
    say(&d, &["PDU A"]);
    say(&d, &["UPS A"]);
    say(&d, &["UPS A", "PDU A"]);
    let f = Facts::read(&d);
    println!(
        "   sheet feeds: {:?}",
        f.feeds.iter().map(|t| (&t.name, &t.fine, &t.bad, t.dark, t.things.len())).collect::<Vec<_>>()
    );

    println!("\n#22 a server whose two supplies are both needed");
    for drawn in [false, true] {
        let mut d = Document::new("Rack");
        let pa = in_rack(&mut d, 8, "pdu-1u", "PDU A", Some(PowerFeed::A), |_| {});
        let pb = in_rack(&mut d, 9, "pdu-1u", "PDU B", Some(PowerFeed::B), |_| {});
        let h = in_rack(&mut d, 12, "server-1u", "Host", Some(PowerFeed::Both), |d| {
            d.redundancy = Some(Redundancy::None)
        });
        println!(
            "   supplies {:?} needed {}",
            nexmap_rack::parts::supplies_of(d.devices.get(h.as_str()).unwrap()).len(),
            nexmap_rack::parts::supplies_needed(d.devices.get(h.as_str()).unwrap())
        );
        if drawn {
            let own = d.devices.get(h.as_str()).unwrap().clone();
            let ins: Vec<Id> = own
                .interfaces
                .iter()
                .filter(|p| nexmap_rack::gear::is_power_port(&own, p))
                .map(|p| p.id.clone())
                .collect();
            for (s, i) in [&pa, &pb].into_iter().zip(ins) {
                let strip = d.devices.get(s.as_str()).unwrap();
                let out = strip
                    .interfaces
                    .iter()
                    .find(|p| nexmap_rack::power::is_outlet(strip, p))
                    .unwrap()
                    .id
                    .clone();
                d.rack_cables.insert(RackCable::new(
                    PortRef { device_id: h.clone(), iface_id: i },
                    PortRef { device_id: s.clone(), iface_id: out },
                    "#000000",
                ));
            }
            println!("   with {} cords drawn", d.rack_cables.len());
        }
        racks_say(&d);
        say(&d, &["PDU A"]);
    }

    println!("\n#23 said in Lifelines to be in a UPS, while the rack has no outlet for it");
    let mut d = Document::new("Rack");
    in_rack(&mut d, 8, "pdu-1u", "PDU B", Some(PowerFeed::B), |_| {});
    let h = in_rack(&mut d, 12, "server-1u", "Host", Some(PowerFeed::A), |_| {});
    let mut u = Device::new(DeviceType::Ups, 0., 0., d.layers.at(0).unwrap().id.clone());
    u.name = "Floor UPS".into();
    let u_id = u.id.clone();
    d.devices.insert(u);
    d.services.insert(Service { runs_on: vec![Target::device(h.clone())], ..Service::new("Web") });
    println!("   {:?}", Design::new(&d).without_power());
    println!(
        "   plugged {:?}",
        nexmap_running::plan::join(&mut d, &Key::Device(h.clone()), &Key::Device(u_id))
    );
    println!("   {:?}", Design::new(&d).without_power());
    println!("   into the wall {:?}", nexmap_running::plan::plug(&mut d, &h, None));
    println!("   {:?}", Design::new(&d).without_power());
    racks_say(&d);

    println!("\n#24 two UPS on one feed and no strip");
    let mut d = Document::new("Rack");
    in_rack(&mut d, 1, "ups-3u", "UPS 1", Some(PowerFeed::A), |_| {});
    in_rack(&mut d, 4, "ups-3u", "UPS 2", Some(PowerFeed::A), |_| {});
    in_rack(&mut d, 12, "server-1u", "Host", Some(PowerFeed::A), |_| {});
    in_rack(&mut d, 13, "server-1u", "Host 2", Some(PowerFeed::A), |_| {});
    say(&d, &["UPS 1"]);
    say(&d, &["UPS 2"]);
    say(&d, &["mains"]);

    println!("\n#25 a UPS that is over its rating in a power cut");
    let mut d = Document::new("Rack");
    in_rack(&mut d, 1, "ups-3u", "UPS A", Some(PowerFeed::A), |d| d.rated_watts = Some(300.));
    in_rack(&mut d, 8, "pdu-1u", "PDU A", Some(PowerFeed::A), |_| {});
    in_rack(&mut d, 12, "server-1u", "Host", Some(PowerFeed::A), |d| d.watts = Some(900.));
    racks_say(&d);
    say(&d, &["mains"]);
}

/// One way of saying what stops beside another, for one thing that is gone.
fn views(
    doc: &Document,
    only: Option<&Key>,
    out: &mut std::collections::BTreeMap<&'static str, (usize, String)>,
    page: Option<&str>,
) -> usize {
    use nexmap_running::plan::{Is, Weights};
    let (design, net, ways, facts) = (Design::new(doc), Net::new(doc), Ways::new(doc), Facts::read(doc));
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
        let row = weights.all.iter().find(|w| w.0 == at).map_or((0, 0), |w| (w.1, w.2));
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

fn options() -> nexmap_export::diagram::DiagramOptions {
    Default::default()
}

#[test]
#[ignore = "prints"]
fn all_views() {
    let mut out = Default::default();
    let mut dice = Dice(0x5151_5151_0bad_cafe);
    let mut asked = 0;
    for _ in 0..rounds(1000) {
        let p = random(&mut dice);
        asked += views(&document(&p), None, &mut out, None);
    }
    println!("random: {asked} asked");
    for (what, (n, words)) in &out {
        println!("  {what}: {n}\n      {words}");
    }
    let mut out = Default::default();
    let mut asked = 0;
    for _ in 0..rounds(1000) / 40 {
        let doc = document(&random(&mut dice));
        let page = String::from_utf8(nexmap_export::viewer::html(&doc, &options()).bytes).unwrap();
        asked += views(&doc, None, &mut out, Some(&page));
    }
    println!("random with the page: {asked}");
    for (what, (n, words)) in out.iter().filter(|(w, _)| w.contains("page")) {
        println!("  {what}: {n}\n      {words}");
    }
    let mut made: Vec<(&str, Document)> = nexmap_running::sizes::ALL.iter().map(|(n, m)| (*n, m())).collect();
    made.push(("example office", nexmap_running::examples::office()));
    made.push(("example home", nexmap_running::examples::home()));
    made.push(("sample office", nexmap_running::samples::office()));
    made.push(("sample home", nexmap_running::samples::home()));
    for (name, doc) in made {
        let mut out = Default::default();
        let began = std::time::Instant::now();
        let page = String::from_utf8(nexmap_export::viewer::html(&doc, &options()).bytes).unwrap();
        let html = began.elapsed();
        let asked = views(&doc, None, &mut out, Some(&page));
        println!(
            "== {name}: {} devices, {} services, {asked} asked; page {html:?}",
            doc.devices.len(),
            doc.services.len()
        );
        for (what, (n, words)) in &out {
            println!("  {what}: {n}\n      {}", words.chars().take(400).collect::<String>());
        }
    }
}

/// The smallest random design that still shows each difference between the views.
#[test]
#[ignore = "prints"]
fn smallest_views() {
    let mut dice = Dice(0x5151_5151_0bad_cafe);
    let mut done: std::collections::BTreeMap<&'static str, String> = Default::default();
    for _ in 0..rounds(400) {
        let p = random(&mut dice);
        let kinds = |p: &Plan| {
            let mut out = Default::default();
            if !p.devs.is_empty() {
                views(&document(p), None, &mut out, None);
            }
            out
        };
        for what in kinds(&p).into_keys().collect::<Vec<_>>() {
            if done.contains_key(what) {
                continue;
            }
            let mut p = p.clone();
            while let Some(q) = smaller(&p).into_iter().find(|q| kinds(q).contains_key(what)) {
                p = q;
            }
            done.insert(what, format!("{}\n     {p:?}", kinds(&p)[what].1));
        }
    }
    for (what, words) in done {
        println!("* {what}\n     {words}");
    }
}

#[test]
#[ignore = "prints"]
fn unknowns() {
    println!("\n#30 a UPS and a server of which nothing is known");
    let mut d = typed("core: switch\n  a: server\n    Shop: service\nUPS\n  a\n  core");
    say(&d, &["mains"]);
    println!("\n#31 the UPS is known, the server's watts are not");
    d.devices.update(dev(&d, "UPS").as_str(), |u| u.battery_wh = Some(100.));
    say(&d, &["mains"]);
    println!("\n#32 half a minute");
    d.devices.update(dev(&d, "a").as_str(), |u| u.watts = Some(20_000.));
    say(&d, &["mains"]);
    println!("\n#33 retired and planned");
    let mut d = typed(
        "core: switch\n  a: server\n  b: server\n    Shop: service, needs old\n  c: server\n    old: service",
    );
    d.devices.update(dev(&d, "c").as_str(), |u| u.status = Some(Lifecycle::Decommissioned));
    d.services.update(svc(&d, "old").as_str(), |u| u.status = Some(Lifecycle::Decommissioned));
    say(&d, &["a"]);
    say(&d, &["b"]);
    println!("\n#34 names that differ only in a mark");
    let d = typed("core: switch\n  web-1: server\n  web 1: server\n  Web1: server");
    println!("   {:?}", d.devices.iter().map(|d| &d.name).collect::<Vec<_>>());
    println!("\n#35 empty design");
    let d = Document::new("Empty");
    say(&d, &["mains"]);
    say(&d, &["internet"]);
    println!("\n#36 one of 1 and one of 2 people");
    let mut d = typed("Internet > Router\nRouter: router\n  pc: computer");
    person(&mut d, "Ann", &["pc"], &[Target::internet()]);
    say(&d, &["Router"]);
}

/// What should be true and is not yet: one small design for each fault. Take the mark off with
/// the fault.
mod faults {
    use super::*;

    fn end(d: &Document, gone: &str, what: &str) -> f32 {
        let design = Design::new(d);
        let ask = Ask::whole(&design, &[key(d, gone)]).unwrap();
        ask.end(design.at(&key(d, what)).unwrap())
    }

    fn notices(d: &Document, gone: &str) -> usize {
        let design = Design::new(d);
        let ask = Ask::whole(&design, &[key(d, gone)]).unwrap();
        (0..design.things.len())
            .filter(|i| matches!(design.things[*i].key, Key::Person(_)) && ask.notices(*i))
            .count()
    }

    fn set(d: &mut Document, name: &str, change: impl FnOnce(&mut Device)) {
        let id = dev(d, name);
        d.devices.update(id.as_str(), change);
    }

    fn order(d: &Document, gone: &str) -> Vec<String> {
        let design = Design::new(d);
        let ask = Ask::whole(&design, &[key(d, gone)]).unwrap();
        ask.back(&design).into_iter().map(|i| design.things[i].name.to_string()).collect()
    }

    fn is_before(all: &[String], a: &str, b: &str) -> bool {
        all.iter().position(|n| n == a) < all.iter().position(|n| n == b)
    }

    #[test]
    #[ignore = "a load without watts is taken for none, and the battery for one without an end"]
    fn a_battery_with_an_unknown_load_is_not_said_to_hold() {
        let d = typed("core: switch\n  a: server\n    Shop: service\nUPS\n  a\n  core");
        let design = Design::new(&d);
        let ask = Ask::whole(&design, &[Key::Mains]).unwrap();
        assert_ne!(ask.sentence(&design), "Nothing else stops.");
    }

    #[test]
    #[ignore = "the page answers nothing for the line itself"]
    fn the_page_does_not_say_that_nothing_stops_without_the_line() {
        let doc = nexmap_running::examples::office();
        let line = doc.devices.iter().position(|d| d.device_type == DeviceType::Isp).unwrap();
        assert!(line < doc.devices.len());
        let mut out = Default::default();
        let page = String::from_utf8(nexmap_export::viewer::html(&doc, &options()).bytes).unwrap();
        let id = doc.devices.at(line).unwrap().id.clone();
        views(&doc, Some(&Key::Device(id)), &mut out, Some(&page));
        assert!(!out.keys().any(|w| w.contains("page")), "{out:?}");
    }

    #[test]
    #[ignore = "a way that starts nowhere counts as there"]
    fn somebody_without_a_device_misses_the_internet() {
        let mut d = typed("Internet > Router");
        person(&mut d, "Family", &[], &[Target::internet()]);
        assert_eq!(notices(&d, "Internet"), 1);
    }

    #[test]
    #[ignore = "the internet is taken for reached where no cable is drawn"]
    fn what_needs_the_internet_misses_it_without_a_cable_drawn() {
        let mut d = typed("Internet > Router\nbox: server\n  Sync: service");
        let sync = svc(&d, "Sync");
        d.services.update(sync.as_str(), |s| s.needs = vec![Need::new([Target::internet()])]);
        assert!(end(&d, "Internet", "Sync").is_finite());
    }

    #[test]
    #[ignore = "the second of two counts for nothing when the way to it is not drawn"]
    fn the_second_name_server_counts_also_without_a_cable_drawn() {
        let d = typed(
            "core: switch\n  a: server\n    dns-1: service\n  c: server\n    Web: service, needs dns-1 or dns-2\nb: server\n  dns-2: service",
        );
        assert!(end(&d, "dns-1", "Web").is_infinite());
    }

    #[test]
    #[ignore = "what is cut off is worked out from the links of the diagram alone"]
    fn a_switch_that_is_cabled_in_the_rack_cuts_off_what_hangs_on_it() {
        let mut d = Document::new("Rack");
        let sw = in_rack(&mut d, 14, "sw-48", "Switch", None, |_| {});
        let core = in_rack(&mut d, 16, "sw-48", "Core", None, |_| {});
        let host = in_rack(&mut d, 10, "server-1u", "Host", None, |_| {});
        cable(&mut d, (&sw, 0), (&host, 0));
        cable(&mut d, (&sw, 2), (&core, 0));
        let design = Design::new(&d);
        assert!(!Ask::whole(&design, &[key(&d, "Switch")]).unwrap().cut.is_empty());
    }

    #[test]
    #[ignore = "half of a load is counted that is whole in a power cut"]
    fn the_time_of_a_battery_is_that_of_a_power_cut() {
        let mut d = typed("Router\nbox: server\n  Web: service\nups: UPS\n  box");
        set(&mut d, "box", |x| x.watts = Some(200.));
        set(&mut d, "ups", |x| x.battery_wh = Some(200.));
        let bx = dev(&d, "box");
        d.plugs.insert(Plug::new(bx, None));
        assert_eq!(end(&d, "mains", "box"), 60.);
        let facts = Facts::read(&d);
        let said = nexmap_export::onesheet::stops::cut_words(&facts, 0);
        assert!(said.contains("60 minutes") || said.contains("1 hour"), "{said}");
    }

    #[test]
    #[ignore = "the second battery begins again when the first is empty"]
    fn a_battery_in_the_rooms_is_not_filled_by_another_one_that_ends() {
        let mut d = typed("a: server\nb: server\nups 1: UPS\n  a\nups 2: UPS\n  b");
        set(&mut d, "ups 1", |x| x.battery_wh = Some(50.));
        set(&mut d, "ups 2", |x| x.battery_wh = Some(100.));
        set(&mut d, "a", |x| x.watts = Some(100.));
        set(&mut d, "b", |x| x.watts = Some(100.));
        let net = Net::new(&d);
        let mut tale = Tale::happen(&net, Mishap::Outage, 0., &Tale::calm(&net));
        // The clock of the rooms begins again with each step.
        let clock = 32. * nexmap_running::tale::MINUTE;
        tale = tale.runs_out(&net, clock).unwrap();
        let left = tale.left(net.of(&dev(&d, "ups 2")).unwrap(), 0.).unwrap();
        assert!(left < 31., "{left}");
    }

    #[test]
    #[ignore = "only needs between services count for the order"]
    fn the_storage_starts_before_what_needs_it() {
        let mut d = typed(
            "core: switch\n  one: server\n    db: service\n  two: server\n    api: service, needs db\n  vault: NAS",
        );
        let (db, vault) = (svc(&d, "db"), dev(&d, "vault"));
        d.services.update(db.as_str(), |s| s.needs = vec![Need::new([Target::device(vault)])]);
        let all = order(&d, "mains");
        assert!(is_before(&all, "vault", "db"), "{all:?}");
    }

    #[test]
    #[ignore = "a need without a word for what it is goes with what filled it"]
    fn a_need_stays_and_is_missing_when_what_filled_it_is_deleted() {
        let mut d = typed("box: server\n  Mine: service\n  Web: service, needs Mine");
        let mine = svc(&d, "Mine");
        d.remove_services(&[mine].into());
        let web = svc(&d, "Web");
        assert_eq!(d.services.get(web.as_str()).unwrap().needs.len(), 1);
    }

    #[test]
    #[ignore = "a service that moves is lost when its first host goes a step later than the switch"]
    fn a_service_moves_whatever_goes_first() {
        let mut d = typed(
            "Internet > gate\ngate: router\n  core: switch\n    a: server\n  b: server\nups: UPS\n  gate\n  b",
        );
        let mut strip = Device::new(DeviceType::Ups, 0., 0., d.layers.at(0).unwrap().id.clone());
        (strip.name, strip.look) = ("strip".into(), Some("strip".into()));
        let (a, b, on) = (dev(&d, "a"), dev(&d, "b"), strip.id.clone());
        d.devices.insert(strip);
        d.plugs.insert(Plug::new(a.clone(), Some(on)));
        for n in ["gate", "b"] {
            set(&mut d, n, |x| x.watts = Some(10.))
        }
        let mut shop = Service::new("Shop");
        shop.runs_on = vec![Target::device(a), Target::device(b)];
        shop.needs = vec![Need::new([Target::internet()])];
        d.services.insert(shop);
        assert!(end(&d, "mains", "Shop") > 1.);
    }

    #[test]
    #[ignore = "a rack without a free outlet wins over what was plugged in by hand"]
    fn a_machine_that_is_plugged_in_by_hand_has_power() {
        let mut d = Document::new("Rack");
        in_rack(&mut d, 8, "pdu-1u", "PDU B", Some(PowerFeed::B), |_| {});
        let host = in_rack(&mut d, 12, "server-1u", "Host", Some(PowerFeed::A), |_| {});
        let mut ups = Device::new(DeviceType::Ups, 0., 0., d.layers.at(0).unwrap().id.clone());
        ups.name = "Floor UPS".into();
        let into = ups.id.clone();
        d.devices.insert(ups);
        nexmap_running::plan::plug(&mut d, &host, Some(&into)).unwrap();
        d.services.insert(Service { runs_on: vec![Target::device(host)], ..Service::new("Web") });
        assert!(Design::new(&d).without_power().is_none());
    }

    #[test]
    #[ignore = "a UPS never gives up for what it cannot carry"]
    fn a_ups_that_cannot_carry_both_halves_stops() {
        let mut d = Document::new("Rack");
        for (n, feed) in [("A", PowerFeed::A), ("B", PowerFeed::B)] {
            let at = if n == "A" { 0 } else { 1 };
            in_rack(&mut d, 1 + 3 * at, "ups-3u", &format!("UPS {n}"), Some(feed.clone()), |d| {
                d.rated_watts = Some(1000.)
            });
            in_rack(&mut d, 8 + at, "pdu-1u", &format!("PDU {n}"), Some(feed), |_| {});
        }
        for n in 0..4 {
            in_rack(&mut d, 12 + n, "server-1u", &format!("Host {n}"), Some(PowerFeed::Both), |d| {
                d.watts = Some(400.)
            });
        }
        assert!(end(&d, "PDU A", "Host 0").is_finite());
    }
}
