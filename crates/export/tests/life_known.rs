//! "What stops if…?" with its three answers, beside a calculation of its own.
//!
//! Written from the decisions alone (2026-12-30) and without a look at how the app does it. It
//! has no steps: something runs while there is any way for it to run, so no order can matter.
//! What is not recorded is tried both ways, the best and the worst. Where both say the same the
//! answer is certain, and where they do not it is not known.

#![allow(clippy::unwrap_used)]

use nexmap_model::*;
use nexmap_running::plan::{Ask, Design, Key};

#[path = "life_views/away.rs"]
mod away;
#[path = "life_views/dark.rs"]
mod dark;
#[path = "life_views/fast.rs"]
mod fast;
#[path = "life_views/feeds.rs"]
mod feeds;
#[path = "life_views/late.rs"]
mod late;
#[path = "life_views/mixed.rs"]
mod mixed;
#[path = "life_views/most.rs"]
mod most;
#[path = "life_views/open.rs"]
mod open;
#[path = "life_paper/mod.rs"]
mod paper;
#[path = "life_views/planned.rs"]
mod planned;
#[path = "life_views/rooms.rs"]
mod rooms;
#[path = "life_views/said.rs"]
mod said;
#[path = "life_views/second.rs"]
mod second;
#[path = "life_views/strays.rs"]
mod strays;
#[path = "life_views/times.rs"]
mod times;
#[path = "life_views/mod.rs"]
mod views;
#[path = "life_views/random.rs"]
mod views_random;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum To {
    Dev(usize),
    Svc(usize),
    Net,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Status {
    #[default]
    Used,
    Planned,
    Out,
}

#[derive(Clone, Debug)]
struct Dev {
    kind: DeviceType,
    /// A strip or a transfer switch, which has no battery.
    strip: bool,
    transfer: bool,
    /// What the battery holds, for a UPS.
    wh: Option<f64>,
    watts: Option<f64>,
    /// What it can carry, for a UPS or a strip.
    rated: Option<f64>,
    /// In the one rack, on feed A (0), B (1) or both (2).
    rack: Option<u8>,
    status: Status,
}

/// How two devices are joined.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum How {
    Link,
    Cable,
    Both,
    /// A cable over a patch panel, with a link that says the same or without.
    Panel,
    PanelAndLink,
    /// A link of the type VPN.
    Vpn,
}

#[derive(Clone, Debug)]
struct Want {
    any: Vec<To>,
    least: usize,
    optional: bool,
}

#[derive(Clone, Debug, Default)]
struct Svc {
    hosts: Vec<To>,
    needs: Vec<Want>,
    data: Vec<To>,
    through: Option<usize>,
    /// Needs that were proposed and that nobody has accepted. They never count.
    guesses: Vec<To>,
    status: Status,
}

#[derive(Clone, Debug)]
struct Who {
    at: Vec<usize>,
    needs: Vec<Want>,
}

#[derive(Clone, Debug, Default)]
struct Plan {
    devs: Vec<Dev>,
    links: Vec<(usize, usize, bool, How)>,
    plugs: Vec<(usize, Option<usize>)>,
    svcs: Vec<Svc>,
    who: Vec<Who>,
}

#[derive(Clone, Default, Debug)]
struct Broken {
    mains: bool,
    net: bool,
    dev: Vec<usize>,
    svc: Vec<usize>,
    /// Cords and links that are pulled out, by their place in the plan. Only Rooms can do that.
    cords: Vec<usize>,
    links: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum End {
    GoesOn,
    /// Stops after this many minutes.
    Stops(f64),
    /// Stops when a battery is empty, and nobody can say when that is.
    Later,
    NotKnown,
    /// Did not run before either.
    Off,
}

/// Which way everything goes that is not recorded.
#[derive(Clone, Copy, Debug)]
struct World {
    /// Places and ways that nobody has drawn are as good as they can be, or as bad.
    kind: bool,
    /// The same for a link without a cable, and for a load that may be too much.
    links: bool,
    loads: bool,
    /// A battery of which the time is not known lasts long, or is empty at once: as nobody knows
    /// what it holds, what hangs on it, or both.
    lasts: [bool; 3],
    /// Planned things take part.
    planned: bool,
}

impl World {
    fn of(kind: bool, lasts: bool, planned: bool) -> Self {
        Self { kind, links: kind, loads: kind, lasts: [lasts; 3], planned }
    }
}

/// Whether a cloud that hangs on a device of ours, and not on the line, has the internet by
/// itself. Then an office with one beside its firewall would not be without internet when its
/// only line fails.
const CLOUDS_BESIDE_COUNT: bool = false;

const NEVER: f64 = f64::INFINITY;
const LONG: f64 = 1e9;

static NOTHING: Broken =
    Broken { mains: false, net: false, dev: vec![], svc: vec![], cords: vec![], links: vec![] };

fn is_ups(d: &Dev) -> bool {
    d.kind == DeviceType::Ups && !d.strip
}

fn passes(d: &Dev) -> bool {
    use DeviceType::*;
    let kinds = [Vpc, CloudSubnet, InternetGateway, NatGateway, RouteTable, SecurityGroup];
    let boxes = [Modem, Ont, MediaConverter, SatelliteTerminal, CellularRouter];
    matches!(d.kind, Switch | Router | Firewall | AccessPoint | LoadBalancer | Isp | Cloud)
        || kinds.contains(&d.kind)
        || boxes.contains(&d.kind)
}

/// What only ever stands for something at a provider. All of them follow the rules for a cloud. What
/// may as well stand in a rack of one's own, such as Kubernetes or a VPN gateway, is not among them.
const AT_A_PROVIDER: [DeviceType; 10] = {
    use DeviceType::*;
    [
        Cloud,
        Vpc,
        CloudSubnet,
        InternetGateway,
        NatGateway,
        RouteTable,
        SecurityGroup,
        ManagedDb,
        Serverless,
        Cdn,
    ]
};

fn is_cloud(d: &Dev) -> bool {
    AT_A_PROVIDER.contains(&d.kind)
}

/// The internet: a line, or a cloud in a design that draws no line.
fn is_line(p: &Plan, d: usize) -> bool {
    match p.devs[d].kind {
        DeviceType::Isp => true,
        DeviceType::Cloud => !p.devs.iter().any(|o| o.kind == DeviceType::Isp),
        _ => false,
    }
}

/// What is counted as a device: no power, no line, and nothing that is somebody else's.
fn is_ours(p: &Plan, d: usize) -> bool {
    !matches!(p.devs[d].kind, DeviceType::Ups | DeviceType::Isp) && !is_cloud(&p.devs[d])
}

fn own_power(d: &Dev) -> bool {
    matches!(d.kind, DeviceType::Laptop | DeviceType::Mobile | DeviceType::Isp) || is_cloud(d)
}

struct Calc<'a> {
    p: &'a Plan,
    w: World,
    b: &'a Broken,
    lines: Vec<usize>,
    /// Which ways count in this world.
    ways: Vec<(usize, usize)>,
    /// The cords that are out by now.
    cords: &'a [usize],
    /// At rest: what runs, and what is joined.
    calm: Vec<bool>,
    calm_g: Vec<usize>,
    /// What has the internet by itself: the lines, and the clouds that hang on one of them, or on
    /// such a cloud.
    outside: Vec<bool>,
    /// What has a way of its own beside a line, for all that is joined to it without a VPN.
    own_ways: Vec<bool>,
}

/// A place in the network: a device, the internet, or nobody has said.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    Dev(usize),
    Net,
    Unknown,
    /// Where people are who are at no device: anywhere that things can be used from.
    Somewhere,
}

fn has_cable(p: &Plan, d: usize) -> bool {
    p.links.iter().any(|l| !matches!(l.3, How::Link | How::Vpn) && (l.0 == d || l.1 == d))
}

fn is_vpn(p: &Plan, a: usize, b: usize) -> bool {
    p.links.iter().any(|l| l.3 == How::Vpn && ((l.0, l.1) == (a, b) || (l.0, l.1) == (b, a)))
}

/// A link that is drawn while both of its ends are cabled in the racks to something else.
fn is_doubtful(p: &Plan, l: &(usize, usize, bool, How)) -> bool {
    matches!(l.3, How::Link | How::Vpn) && has_cable(p, l.0) && has_cable(p, l.1)
}

/// What gear in the rack is fed by where nobody has drawn its cords: the strip of its feed, or
/// the UPS of that feed where the rack has no strips, or the wall. A strip hangs on the UPS of its
/// feed. With strips in the rack and none on its own feed, it has no outlet. For gear in use what is
/// planned or out of use is not there: nobody has plugged it in, so it is in what works today.
fn in_rack(p: &Plan, d: usize, feed: u8) -> Vec<Option<usize>> {
    let is_there = |o: &Dev| p.devs[d].status != Status::Used || o.status == Status::Used;
    let on = |strip: bool, f: u8| {
        (0..p.devs.len()).find(|i| {
            let o = &p.devs[*i];
            o.kind == DeviceType::Ups && o.strip == strip && o.rack == Some(f) && is_there(o)
        })
    };
    if p.devs[d].kind == DeviceType::Ups {
        return vec![on(false, feed).filter(|_| p.devs[d].strip)];
    }
    let any_strip = on(true, 0).is_some() || on(true, 1).is_some();
    let feeds = (0..2).filter(|f| feed == 2 || feed == *f);
    feeds
        .filter_map(|f| match on(true, f) {
            Some(strip) => Some(Some(strip)),
            None if any_strip => None,
            None => Some(on(false, f)),
        })
        .collect()
}

fn sources(p: &Plan, d: usize) -> Vec<Option<usize>> {
    let said: Vec<Option<usize>> = p.plugs.iter().filter(|c| c.0 == d).map(|c| c.1).collect();
    if !said.is_empty() {
        return said;
    }
    if let Some(feed) = p.devs[d].rack {
        return in_rack(p, d, feed);
    }
    use DeviceType::*;
    let mut out = Vec::new();
    for (a, b, poe, _) in &p.links {
        for (from, to) in [(*a, *b), (*b, *a)] {
            let usual = matches!(p.devs[d].kind, AccessPoint | Camera) && p.devs[from].kind == Switch;
            let core = |k: &DeviceType| matches!(k, Switch | Router | Firewall);
            if to == d && (usual || *poe && core(&p.devs[from].kind) && !core(&p.devs[d].kind)) {
                out.push(Some(from));
            }
        }
    }
    if out.is_empty() { vec![None] } else { out }
}

impl<'a> Calc<'a> {
    fn new(p: &'a Plan, b: &'a Broken, w: World) -> Self {
        let lines =
            (0..p.devs.len()).filter(|i| is_line(p, *i) && Self::counts(w, p.devs[*i].status)).collect();
        let ways = Self::ways(p, w, &[]);
        let mut own = Self {
            p,
            w,
            b,
            lines,
            ways,
            cords: &[],
            calm: vec![],
            calm_g: vec![],
            outside: vec![],
            own_ways: vec![],
        };
        let none = vec![false; p.devs.len()];
        own.calm = own.power(&Broken::default(), &none);
        own.calm_g = own.groups(&own.calm);
        let is_cloud = |d: usize| own.calm[d] && is_cloud(&p.devs[d]);
        let mut outside: Vec<bool> = (0..p.devs.len())
            .map(|d| own.lines.contains(&d) && own.calm[d] || CLOUDS_BESIDE_COUNT && is_cloud(d))
            .collect();
        for _ in 0..p.devs.len() {
            for (a, b) in &own.ways {
                for (from, to) in [(*a, *b), (*b, *a)] {
                    outside[to] |= outside[from] && is_cloud(to);
                }
            }
        }
        own.own_ways = (0..p.devs.len()).map(|d| own.calm[d] && second::has_own_way(p, d)).collect();
        own.outside = outside;
        // All that was before is from before anything was pulled out.
        (own.ways, own.cords) = (Self::ways(p, w, &b.links), &b.cords);
        own
    }

    fn ways(p: &Plan, w: World, without: &[usize]) -> Vec<(usize, usize)> {
        let all = p.links.iter().enumerate().filter(|(i, _)| !without.contains(i));
        all.filter(|(_, l)| w.links || !is_doubtful(p, l)).map(|(_, l)| (l.0, l.1)).collect()
    }

    /// Whether something still reaches the internet, over a line or a cloud that has it by itself.
    /// Where the internet itself is gone, no cloud has it.
    fn is_online(&self, d: usize, up: &[bool], g: &[usize]) -> bool {
        (0..up.len())
            .any(|o| self.outside[o] && up[o] && g[o] == g[d] && (!self.b.net || self.lines.contains(&o)))
            || !self.b.net && self.is_near_a_way(d, up)
    }

    /// Whether something with a way of its own is joined to it, over no VPN.
    fn is_near_a_way(&self, d: usize, up: &[bool]) -> bool {
        let ways: Vec<usize> = (0..up.len()).filter(|o| self.own_ways[*o] && up[*o]).collect();
        if ways.is_empty() {
            return false;
        }
        let near = self.joined_by(up, &|a, b| !is_vpn(self.p, a, b));
        ways.iter().any(|o| near[*o] == near[d])
    }

    fn counts(w: World, s: Status) -> bool {
        s == Status::Used || s == Status::Planned && w.planned
    }

    fn live(&self, d: usize, up: &[bool], mains: bool) -> Vec<Option<usize>> {
        // One of two cords to the same place is as good as both.
        let is_out = |s: &Option<usize>| {
            let mut own = self.p.plugs.iter().enumerate().filter(|(_, c)| c.0 == d && c.1 == *s).peekable();
            own.peek().is_some() && own.all(|(i, _)| self.cords.contains(&i))
        };
        let all = sources(self.p, d).into_iter().filter(|s| !is_out(s));
        all.filter(|s| s.map_or(!mains, |s| up[s])).collect()
    }

    /// What has power, when these have given out.
    fn power(&self, b: &Broken, out: &[bool]) -> Vec<bool> {
        let p = self.p;
        let mut up: Vec<bool> = (0..p.devs.len())
            .map(|i| {
                !b.dev.contains(&i) && Self::counts(self.w, p.devs[i].status) && !(b.net && is_line(p, i))
            })
            .collect();
        loop {
            let next: Vec<bool> = (0..up.len())
                .map(|i| {
                    let d = &p.devs[i];
                    let fed = || !self.live(i, &up, b.mains).is_empty();
                    up[i] && if is_ups(d) { !out[i] } else { own_power(d) || fed() && !out[i] }
                })
                .collect();
            if next == up {
                return up;
            }
            up = next;
        }
    }

    fn groups(&self, up: &[bool]) -> Vec<usize> {
        self.joined_by(up, &|_, _| true)
    }

    /// The same over some of the ways.
    fn joined_by(&self, up: &[bool], counts: &dyn Fn(usize, usize) -> bool) -> Vec<usize> {
        let mut g: Vec<usize> = (0..up.len()).collect();
        loop {
            let before = g.clone();
            for (a, b) in &self.ways {
                if up[*a] && up[*b] && counts(*a, *b) {
                    let low = g[*a].min(g[*b]);
                    (g[*a], g[*b]) = (low, low);
                }
            }
            if g == before {
                return g;
            }
        }
    }

    /// The watts on each device that are known, and whether there are others.
    fn loads(&self, up: &[bool], mains: bool) -> Vec<(f64, bool)> {
        fn give(c: &Calc, d: usize, w: (f64, bool), up: &[bool], mains: bool, out: &mut Vec<(f64, bool)>) {
            out[d] = (out[d].0 + w.0, out[d].1 || w.1);
            let live = c.live(d, up, mains);
            for s in live.iter().flatten() {
                give(c, *s, (w.0 / live.len() as f64, w.1), up, mains, out);
            }
        }
        let mut out = vec![(0., false); up.len()];
        for (i, d) in self.p.devs.iter().enumerate() {
            if up[i] && d.kind != DeviceType::Ups && d.kind != DeviceType::Isp {
                give(self, i, (d.watts.unwrap_or(0.), d.watts.is_none()), up, mains, &mut out);
            }
        }
        out
    }

    fn joined(&self, a: Place, b: Place, up: &[bool], g: &[usize]) -> bool {
        // Something that passes the network on is gone, so what is not drawn may have hung on it.
        let gone = || (0..up.len()).any(|i| self.calm[i] && !up[i] && passes(&self.p.devs[i]));
        let maybe = |sure: bool| sure && (self.w.kind || !gone());
        let line = || !self.b.net && (self.lines.is_empty() || self.lines.iter().any(|l| up[*l]));
        match (a, b) {
            (Place::Net, Place::Net) => true,
            // Which cable they use is written nowhere, and makes nothing doubtful. A machine with
            // nobody left to talk to is out of their reach too.
            (Place::Somewhere, Place::Net) | (Place::Net, Place::Somewhere) => line(),
            (Place::Somewhere, Place::Dev(d)) | (Place::Dev(d), Place::Somewhere) => {
                // Somebody else's cloud is reached over the internet from anywhere.
                let is_cloud = is_cloud(&self.p.devs[d]) && !is_line(self.p, d);
                !self.is_alone(d, up, g) && (!is_cloud || line())
            }
            (Place::Somewhere, _) | (_, Place::Somewhere) => true,
            (Place::Dev(a), Place::Dev(b)) => {
                let is_drawn = self.is_reached(a, b, up, g) && self.is_reached(b, a, up, g);
                g[a] == g[b] && is_drawn || self.calm_g[a] != self.calm_g[b] && maybe(true)
            }
            (Place::Dev(d), Place::Net) | (Place::Net, Place::Dev(d)) => {
                let (drawn, now) = (self.had_line(d), self.has_internet(d, up, g));
                now && !self.b.net || !drawn && maybe(line())
            }
            (_, Place::Net) | (Place::Net, _) => maybe(line()),
            (Place::Unknown, _) | (_, Place::Unknown) => maybe(true),
        }
    }

    /// It had others to talk to, and has none now.
    fn is_alone(&self, d: usize, up: &[bool], g: &[usize]) -> bool {
        let others = |up: &[bool], g: &[usize]| {
            (0..up.len()).any(|o| o != d && up[o] && g[o] == g[d] && self.p.devs[o].kind != DeviceType::Ups)
        };
        others(&self.calm, &self.calm_g) && !others(up, g)
    }

    /// Whether it is joined to a line at rest, or to a way of its own beside one.
    fn had_line(&self, d: usize) -> bool {
        self.lines.iter().any(|l| self.calm[*l] && self.calm_g[*l] == self.calm_g[d])
            || self.is_near_a_way(d, &self.calm)
    }

    /// Whether what runs on this device can use the internet now. A cloud is on it itself.
    fn has_internet(&self, d: usize, up: &[bool], g: &[usize]) -> bool {
        let is_cloud = up[d] && is_cloud(&self.p.devs[d]) && !is_line(self.p, d);
        is_cloud && !self.b.net || self.is_online(d, up, g)
    }

    /// The way to a cloud that is drawn beside the line leads over the line all the same, for
    /// everything that has one. A way through such a cloud to something else is as it is drawn.
    fn is_reached(&self, cloud: usize, from: usize, up: &[bool], g: &[usize]) -> bool {
        let beside = is_cloud(&self.p.devs[cloud]) && !self.outside[cloud];
        !beside || cloud == from || !self.had_line(from) || self.has_internet(from, up, g)
    }

    /// Everything that a service can do its work at. Largest set that holds together.
    fn services(&self, up: &[bool], g: &[usize]) -> Vec<Vec<Place>> {
        let p = self.p;
        let machine_gone = (0..up.len())
            .any(|i| self.calm[i] && !up[i] && !passes(&p.devs[i]) && p.devs[i].kind != DeviceType::Ups);
        let mut at: Vec<Vec<Place>> = Vec::new();
        for (i, s) in p.svcs.iter().enumerate() {
            let mut own = Vec::new();
            if !self.b.svc.contains(&i) && Self::counts(self.w, s.status) {
                if s.hosts.is_empty() && (self.w.kind || !machine_gone) {
                    own.push(Place::Unknown);
                }
                for h in &s.hosts {
                    match h {
                        To::Dev(d) if up[*d] => own.push(Place::Dev(*d)),
                        To::Net if !self.b.net => own.push(Place::Net),
                        // It runs on earlier ones only.
                        To::Svc(o) => own.extend(at[*o].iter().copied()),
                        _ => {}
                    }
                }
            }
            at.push(own);
        }
        loop {
            let next: Vec<Vec<Place>> = (0..at.len())
                .map(|i| {
                    let s = &p.svcs[i];
                    let on = |from: &Place| {
                        s.hosts.is_empty()
                            || s.hosts.iter().any(|h| match h {
                                To::Dev(d) => *from == Place::Dev(*d),
                                To::Net => *from == Place::Net,
                                To::Svc(o) => at[*o].contains(from),
                            })
                    };
                    let holds = |from: &Place| {
                        on(from)
                            && s.data.iter().all(|t| self.met(&[*from], *t, up, g, &at))
                            && s.needs.iter().all(|n| self.has(&[*from], n, up, g, &at))
                    };
                    at[i].iter().copied().filter(holds).collect()
                })
                .collect();
            if next == at {
                return at;
            }
            at = next;
        }
    }

    fn met(&self, from: &[Place], to: To, up: &[bool], g: &[usize], at: &[Vec<Place>]) -> bool {
        let far: Vec<Place> = match to {
            To::Dev(d) if up[d] => vec![Place::Dev(d)],
            To::Dev(_) => vec![],
            To::Svc(s) => at[s].clone(),
            To::Net => return !self.b.net && from.iter().any(|a| self.joined(*a, Place::Net, up, g)),
        };
        from.iter().any(|a| far.iter().any(|b| self.joined(*a, *b, up, g)))
    }

    fn has(&self, from: &[Place], want: &Want, up: &[bool], g: &[usize], at: &[Vec<Place>]) -> bool {
        // Nothing left of it is a gap in the design, which is named, and no reason to stop.
        want.optional
            || want.any.is_empty()
            || want.any.iter().filter(|t| self.met(from, **t, up, g, at)).count()
                >= want.least.clamp(1, want.any.len())
    }

    /// What runs: devices, services, and people who have what they need.
    fn all(&self, b: &Broken, out: &[bool]) -> Now {
        let up = self.power(b, out);
        let g = self.groups(&up);
        let at = self.services(&up, &g);
        let p = self.p;
        let door = |s: usize| match p.svcs[s].through {
            Some(t) => at[s].iter().any(|a| at[t].iter().any(|b| self.joined(*a, *b, &up, &g))),
            None => true,
        };
        let who = p.who.iter().map(|w| {
            let mut from: Vec<Place> = w.at.iter().filter(|d| up[**d]).map(|d| Place::Dev(*d)).collect();
            if w.at.is_empty() {
                from.push(Place::Somewhere);
            }
            // What nobody can open is no use to them.
            let open = |n: &Want| {
                let any = n
                    .any
                    .iter()
                    .copied()
                    .filter(|t| !matches!(t, To::Svc(s) if !door(*s)))
                    .collect::<Vec<_>>();
                let least = n.least.clamp(1, n.any.len().max(1));
                n.optional
                    || n.any.is_empty()
                    || any.iter().filter(|t| self.met(&from, **t, &up, &g, &at)).count() >= least
            };
            !from.is_empty() && w.needs.iter().all(open)
        });
        // Where no line was in reach, it is cut off when it had others to talk to and has none.
        let cut = (0..up.len())
            .map(|d| match self.had_line(d) {
                // Somebody else's machine is not cut off when we are.
                _ if is_cloud(&p.devs[d]) => false,
                true => up[d] && !self.is_online(d, &up, &g),
                false => up[d] && self.is_alone(d, &up, &g),
            })
            .collect();
        let who: Vec<bool> = who.collect();
        let cut: Vec<bool> = cut;
        // "Without internet" is what still has the greater part of the others: at least half of
        // all that still runs of what was joined, and at least one other.
        let still = |d: usize, own: &[usize]| {
            (0..up.len()).filter(|o| up[*o] && self.calm[*o] && is_ours(p, *o) && own[*o] == own[d]).count()
        };
        let offline = (0..up.len())
            .map(|d| {
                let with = (0..up.len()).filter(|o| up[*o] && is_ours(p, *o) && g[*o] == g[d]).count();
                cut[d] && with > 1 && 2 * with >= still(d, &self.calm_g)
            })
            .collect();
        // Whoever says nothing of what they must have notices when every device of theirs is gone
        // or cut off.
        let says_nothing = |w: &Who| w.needs.iter().all(|n| n.optional || n.any.is_empty());
        let quiet = |w: &Who| says_nothing(w) && !w.at.is_empty();
        let calm = p
            .who
            .iter()
            .zip(&who)
            .map(|(w, ok)| *ok && !(quiet(w) && w.at.iter().all(|d| !up[*d] || cut[*d])));
        Now {
            calm: calm.collect(),
            who,
            svc: at.iter().map(|a| !a.is_empty()).collect(),
            parts: self.parts(&up, &g),
            dev: up,
            cut,
            offline,
        }
    }

    /// Every network that has fallen into parts. A part is two or more devices of ours that still
    /// run. Networks that were apart before are nothing new.
    fn parts(&self, up: &[bool], g: &[usize]) -> Vec<Fallen> {
        let n = up.len();
        let is_in =
            |d: usize, was: usize| self.calm_g[d] == was && self.calm[d] && up[d] && is_ours(self.p, d);
        let split = |was: usize| {
            let own = |now: usize| (0..n).filter(|d| is_in(*d, was) && g[*d] == now).collect::<Vec<_>>();
            let parts: Vec<Vec<usize>> = (0..n).map(own).filter(|part| part.len() > 1).collect();
            let online = parts.iter().filter(|part| self.is_online(part[0], up, g)).count();
            (parts.len() > 1).then_some(Fallen { parts, online: online > 1 })
        };
        (0..n).filter_map(split).collect()
    }
}

/// One network that is in parts at some moment.
#[derive(Clone, Debug, Default, PartialEq)]
struct Fallen {
    parts: Vec<Vec<usize>>,
    /// Two or more of them still have internet, so they may reach each other over that.
    online: bool,
}

struct Now {
    /// People who notice nothing.
    calm: Vec<bool>,
    dev: Vec<bool>,
    svc: Vec<bool>,
    who: Vec<bool>,
    cut: Vec<bool>,
    /// Those of them that still have the greater part of the others.
    offline: Vec<bool>,
    parts: Vec<Fallen>,
}

/// What is told of one network that falls into parts.
#[derive(Clone, Debug, PartialEq)]
struct Split {
    when: Moment,
    /// Which devices are in which part. `None` where it does fall into some for certain, and into
    /// which hangs on what is not written down.
    parts: Option<Vec<Vec<usize>>>,
    /// Whether two or more of them still have internet. `None` where that is open.
    online: Option<bool>,
    /// Where the parts are open: what that can hang on. The app gives one, and it has to be the
    /// right one where there is only one.
    why: Vec<Open>,
}

/// What is not written down.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Open {
    /// A link has no cable.
    Link,
    /// What something draws.
    Load,
    /// How long a battery lasts.
    Battery,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Moment {
    AtOnce,
    /// When a battery is empty, and after how many minutes if that can be known.
    Later(Option<f64>),
    /// Whether at all.
    NotKnown,
}

/// What is told of all of them.
#[derive(Clone, Debug, Default, PartialEq)]
struct Parts {
    /// Those that fall first, each network for itself, and those of which it is not known.
    first: Vec<Split>,
    /// Whether there are more parts later. `None` where that is open.
    more: Option<bool>,
    /// Which comes first cannot be known, or whether it is at once. Nothing says how to tell that.
    is_open: bool,
}

/// How everything goes in one world.
struct Course {
    ends: [Vec<Option<f64>>; 5],
    /// Who is cut off at once, and has only lost the internet.
    offline: Vec<bool>,
    /// Which services at somebody else's go on at once, and nobody here reaches them any more.
    away: Vec<bool>,
    /// Devices, services and people that go on in the end with less than they had.
    less: [Vec<bool>; 3],
    /// What is in parts at each moment, the first being at once.
    parts: Vec<(f64, Vec<Fallen>)>,
}

struct Ends {
    dev: Vec<End>,
    svc: Vec<End>,
    who: Vec<End>,
    /// When people notice, also those who can go on and sit at something that is cut off.
    notice: Vec<End>,
    cut: Vec<End>,
    /// Of what is cut off at once: "without internet", or "cut off". `None` for the others.
    offline: Vec<Option<bool>>,
    /// Told as a way out that is left alone and is none, or is one and told as cut off.
    misplaced: Vec<usize>,
    parts: Parts,
}

/// When everything stops, in one world. `None` for what did not run before.
fn when(p: &Plan, b: &Broken, w: World) -> Course {
    in_turn(p, &[(0., b.clone())], w)
}

/// The same where one thing happens after another, each with the minute at which it does and all that
/// is broken from then on.
fn in_turn(p: &Plan, turns: &[(f64, Broken)], w: World) -> Course {
    let mut turns = turns.iter();
    let mut b = &turns.next().expect("something happens").1;
    let mut c = Calc::new(p, b, w);
    let n = p.devs.len();
    let none = Broken::default();
    let calm = Calc::new(p, &none, w);
    let rest = calm.all(&none, &vec![false; n]);
    let calm_loads = calm.loads(&rest.dev, false);
    let mut out = vec![false; n];
    let mut left: Vec<f64> = p.devs.iter().map(|d| d.wh.unwrap_or(0.)).collect();
    let mut ends: [Vec<Option<f64>>; 5] = [&rest.dev, &rest.svc, &rest.who, &rest.dev, &rest.who]
        .map(|r| r.iter().map(|up| up.then_some(NEVER)).collect());
    let mut clock = 0.;
    let (mut offline, mut away, mut parts) = (None, None, Vec::new());
    loop {
        // What cannot carry what it gets now gives out, all of those at once, and again.
        let (now, loads, used) = loop {
            let now = c.all(b, &out);
            let loads = c.loads(&now.dev, b.mains);
            let on = |u: usize| is_ups(&p.devs[u]) && now.dev[u] && c.live(u, &now.dev, b.mains).is_empty();
            let used: Vec<usize> = (0..n).filter(|u| on(*u) && (loads[*u].0 > 0. || loads[*u].1)).collect();
            let gives = |i: usize| {
                let Some(rated) = p.devs[i].rated.filter(|_| now.dev[i]) else { return false };
                let more = loads[i].0 > calm_loads[i].0 + 1e-6 || used.contains(&i);
                // More of an unknown load is on it: another device, or a bigger share.
                let maybe = loads[i].1 && (more || c.gets_more(&calm, i, &rest.dev, &now.dev, b.mains));
                more && loads[i].0 > rated + 1e-6 || maybe && !w.loads
            };
            let more: Vec<usize> = (0..n).filter(|i| !out[*i] && gives(*i)).collect();
            if more.is_empty() {
                break (now, loads, used);
            }
            more.into_iter().for_each(|i| out[i] = true);
        };
        for (ends, up) in ends.iter_mut().zip([&now.dev, &now.svc, &now.who]) {
            for (end, up) in ends.iter_mut().zip(up) {
                if *end == Some(NEVER) && !up {
                    *end = Some(clock);
                }
            }
        }
        for (end, calm) in ends[4].iter_mut().zip(&now.calm) {
            if *end == Some(NEVER) && !calm {
                *end = Some(clock);
            }
        }
        for (end, cut) in ends[3].iter_mut().zip(&now.cut) {
            if *end == Some(NEVER) && *cut {
                *end = Some(clock);
            }
        }
        parts.push((clock, now.parts));
        let offline = offline.get_or_insert(now.offline);
        let away = away.get_or_insert_with(|| c.away(&rest.dev, &now.dev));
        let lasts = |u: usize| match (p.devs[u].wh, loads[u].1) {
            (Some(_), false) => left[u] / loads[u].0 * 60.,
            (held, _) if w.lasts[if held.is_some() { 1 } else { 2 * usize::from(loads[u].1) }] => {
                (LONG - clock).max(0.)
            }
            _ => 0.,
        };
        let next = used.iter().map(|u| lasts(*u)).reduce(f64::min);
        if let Some((at, more)) = turns.as_slice().first().filter(|t| next.is_none_or(|n| clock + n > t.0)) {
            for u in &used {
                left[*u] -= loads[*u].0 * (at - clock) / 60.;
            }
            turns.next();
            (clock, b) = (*at, more);
            c = Calc::new(p, b, w);
            continue;
        }
        let Some(next) = next else {
            let less = c.less(&now.dev, b.mains);
            return Course { ends, offline: offline.clone(), away: away.clone(), less, parts };
        };
        let times: Vec<f64> = used.iter().map(|u| lasts(*u)).collect();
        clock += next;
        for (u, time) in used.into_iter().zip(times) {
            left[u] -= loads[u].0 * next / 60.;
            out[u] |= time - next < 0.1;
        }
    }
}

impl Calc<'_> {
    /// Who goes on without something that they do better with, or with none to spare of what they
    /// had more of: one of several supplies, or one of several that a need can be met by.
    fn less(&self, up: &[bool], mains: bool) -> [Vec<bool>; 3] {
        let (p, g) = (self.p, self.groups(up));
        let at = self.services(up, &g);
        let fed = |d: usize| {
            // Two cords into the same place are two all the same.
            let all = sources(p, d).len();
            let left = self.live(d, up, mains).len();
            // A line and a cloud need no power from here.
            let needs_none =
                matches!(p.devs[d].kind, DeviceType::Ups | DeviceType::Isp) || is_cloud(&p.devs[d]);
            up[d] && !needs_none && all > 1 && left < 2
        };
        let is_short = |from: &[Place], w: &Want| {
            let met = w.any.iter().filter(|t| self.met(from, **t, up, &g, &at)).count();
            met < w.any.len() && met <= w.least
        };
        let person = |w: &Who| {
            let mut from: Vec<Place> = w.at.iter().filter(|d| up[**d]).map(|d| Place::Dev(*d)).collect();
            if w.at.is_empty() {
                from.push(Place::Somewhere);
            }
            w.needs.iter().any(|w| is_short(&from, w))
        };
        [
            (0..p.devs.len()).map(fed).collect(),
            p.svcs.iter().zip(&at).map(|(s, at)| s.needs.iter().any(|w| is_short(at, w))).collect(),
            p.who.iter().map(person).collect(),
        ]
    }

    /// Services that run on nothing but the internet or a cloud, that go on, that some device here
    /// reached before, and that none reaches now.
    fn away(&self, before: &[bool], now: &[bool]) -> Vec<bool> {
        let calm = Calc::new(self.p, &NOTHING, self.w);
        let is_out = |place: &Place| match place {
            Place::Net => true,
            Place::Dev(d) => is_cloud(&self.p.devs[*d]) && !is_line(self.p, *d),
            _ => false,
        };
        let reached = |c: &Calc, up: &[bool], places: &[Place]| {
            let g = c.groups(up);
            let here = |d: &usize| up[*d] && is_ours(self.p, *d);
            (0..up.len()).filter(here).any(|d| places.iter().any(|a| c.joined(Place::Dev(d), *a, up, &g)))
        };
        let was = calm.services(before, &calm.groups(before));
        let is = self.services(now, &self.groups(now));
        // Where no line is drawn to anything here, who loses it cannot be said, and that is told.
        let had_line = (0..now.len()).any(|d| before[d] && is_ours(self.p, d) && calm.had_line(d));
        // One cloud that hangs on another is no matter of ours while there is internet here.
        let g = self.groups(now);
        let is_shut = !(0..now.len()).any(|d| now[d] && is_ours(self.p, d) && self.is_online(d, now, &g));
        let away = |s: usize| {
            had_line
                && is_shut
                && !is[s].is_empty()
                && is[s].iter().all(is_out)
                && reached(&calm, before, &was[s])
                && !reached(self, now, &is[s])
        };
        (0..is.len()).map(away).collect()
    }

    /// Whether more of a load that nobody knows hangs on something than before.
    fn gets_more(&self, calm: &Self, i: usize, before: &[bool], now: &[bool], mains: bool) -> bool {
        fn share(c: &Calc, d: usize, to: usize, up: &[bool], mains: bool) -> f64 {
            if d == to {
                return 1.;
            }
            let live = c.live(d, up, mains);
            live.iter().flatten().map(|s| share(c, *s, to, up, mains)).sum::<f64>() / live.len().max(1) as f64
        }
        (0..now.len()).any(|d| {
            let own = &self.p.devs[d];
            own.watts.is_none()
                && !matches!(own.kind, DeviceType::Ups | DeviceType::Isp)
                && now[d]
                && share(self, d, i, now, mains) > share(calm, d, i, before, false) + 1e-6
        })
    }
}

/// What is certain of the parts, from what comes of it in each world.
fn all_parts(p: &Plan, b: &Broken, worlds: &[Course], only_now: bool) -> Parts {
    // One network is what is joined where every link counts.
    let nets = Calc::new(p, b, World::of(true, true, false)).calm_g;
    let mut all: Vec<(Split, Option<bool>)> = Vec::new();
    let mut is_open = false;
    for net in 0..p.devs.len() {
        // In each world: when it first is in parts, into which, and whether there are more later.
        let course = |w: &Course| -> Option<(usize, f64, Fallen, bool)> {
            let own = |all: &[Fallen]| {
                let mut out = Fallen::default();
                for one in all.iter().filter(|f| nets[f.parts[0][0]] == net) {
                    out.parts.extend(one.parts.iter().cloned());
                    out.online |= one.online;
                }
                out.parts.sort();
                out
            };
            let moments = w.parts.iter().take(if only_now { 1 } else { usize::MAX });
            let mut moments = moments.enumerate().map(|(n, (t, all))| (n, *t, own(all)));
            let (n, t, first) = moments.find(|m| !m.2.parts.is_empty())?;
            let more = moments.any(|m| m.2.parts.len() > first.parts.len());
            Some((n, t, first, more))
        };
        // Each thing that is not written down is tried both ways by itself, with the others in every
        // way they can be. Where that alone never changes anything, it is no reason.
        let why = |of: &dyn Fn(&Course) -> Option<Vec<Vec<usize>>>| -> Vec<Open> {
            let all: Vec<_> = (0..32)
                .map(|n| {
                    let bit = |i: usize| n >> i & 1 == 0;
                    let lasts = [bit(2), bit(3), bit(4)];
                    let w = World { links: bit(0), loads: bit(1), lasts, ..World::of(true, true, false) };
                    of(&when(p, b, w))
                })
                .collect();
            let counts = |i: usize| (0..32).any(|n| all[n] != all[n ^ (1 << i)]);
            let reasons = [
                (Open::Link, counts(0)),
                // How long a battery lasts hangs on what it holds and on the load. Where only one of
                // them is not written down, that is the reason.
                (Open::Load, counts(1) || counts(3) || counts(4)),
                (Open::Battery, counts(2) || counts(4)),
            ];
            reasons.into_iter().filter(|r| r.1).map(|r| r.0).collect()
        };
        let found: Vec<_> = worlds.iter().map(course).collect();
        if found.iter().all(Option::is_none) {
            continue;
        }
        let Some(found) = found.into_iter().collect::<Option<Vec<_>>>() else {
            let why = why(&|w| course(w).map(|_| Vec::new()));
            all.push((Split { when: Moment::NotKnown, parts: None, online: None, why }, None));
            continue;
        };
        let (n, t, first, more) = &found[0];
        is_open |= found.iter().any(|f| (f.0 == 0) != (*n == 0));
        let when = match n {
            0 => Moment::AtOnce,
            _ => {
                let same = found.iter().all(|f| (f.1 - t).abs() < 1e-6) && *t < LONG;
                Moment::Later(same.then_some(*t))
            }
        };
        let is_same = found.iter().all(|f| f.2.parts == first.parts);
        let online = found.iter().all(|f| f.2.online == first.online).then_some(first.online);
        let more = found.iter().all(|f| f.3 == *more).then_some(*more);
        let why = if is_same { Vec::new() } else { why(&|w| course(w).map(|c| c.2.parts)) };
        all.push((Split { when, parts: is_same.then(|| first.parts.clone()), online, why }, more));
    }
    // The first moment is told, and that there is more. What may fall apart or not is told too.
    let times: Vec<Moment> = all.iter().map(|s| s.0.when).filter(|w| *w != Moment::NotKnown).collect();
    let first = match times.as_slice() {
        [] => Moment::NotKnown,
        all if all.contains(&Moment::AtOnce) => Moment::AtOnce,
        [one] => *one,
        all => {
            let known = all.iter().map(|w| if let Moment::Later(t) = w { *t } else { None });
            let least = known.collect::<Option<Vec<f64>>>().and_then(|t| t.into_iter().reduce(f64::min));
            is_open |= least.is_none();
            Moment::Later(least)
        }
    };
    let is_first = |s: &Split| match (s.when, first) {
        (Moment::Later(Some(a)), Moment::Later(Some(b))) => (a - b).abs() < 1e-6,
        (when, first) => when == first || when == Moment::NotKnown,
    };
    let (told, later): (Vec<_>, Vec<_>) = all.into_iter().partition(|s| is_first(&s.0));
    let more = match told.iter().all(|s| s.1 == Some(false)) {
        _ if !later.is_empty() || told.iter().any(|s| s.1 == Some(true)) => Some(true),
        true => Some(false),
        false => None,
    };
    Parts { first: told.into_iter().map(|s| s.0).collect(), more, is_open }
}

fn truth(p: &Plan, b: &Broken) -> Ends {
    truth_in_turn(p, &[(0., b.clone())])
}

fn truth_in_turn(p: &Plan, turns: &[(f64, Broken)]) -> Ends {
    // Planned things are asked about in a world where they are there, all others in one without.
    let worlds = |planned: bool| -> Vec<Course> {
        [(true, true), (true, false), (false, true), (false, false)]
            .map(|(kind, lasts)| in_turn(p, turns, World::of(kind, lasts, planned)))
            .into()
    };
    let (used, planned) = (worlds(false), worlds(true));
    let join = |which: usize, i: usize, status: Status| {
        let all = if status == Status::Planned { &planned } else { &used };
        let ends: Vec<Option<f64>> = all.iter().map(|w| w.ends[which][i]).collect();
        // Whether it ran before is not known either: that is said of the design as it is.
        let Some(ends) = ends.into_iter().collect::<Option<Vec<f64>>>() else { return End::Off };
        if ends.iter().all(|e| *e == NEVER) {
            End::GoesOn
        } else if ends.contains(&NEVER) {
            End::NotKnown
        } else if ends.iter().all(|e| (e - ends[0]).abs() < 1e-6) && ends[0] < LONG {
            End::Stops(ends[0])
        } else {
            End::Later
        }
    };
    let word = |i: usize| {
        let is_now = |w: &Course| w.ends[3][i] == Some(0.);
        // Where only the word is open, it is "without internet", which is true either way.
        let is_offline = used.iter().any(|w| w.offline[i]);
        (used.iter().all(is_now) && p.devs[i].status == Status::Used).then_some(is_offline)
    };
    Ends {
        misplaced: Vec::new(),
        offline: (0..p.devs.len()).map(word).collect(),
        parts: all_parts(p, &turns[0].1, &used, false),
        dev: (0..p.devs.len()).map(|i| join(0, i, p.devs[i].status)).collect(),
        svc: (0..p.svcs.len()).map(|i| join(1, i, p.svcs[i].status)).collect(),
        who: (0..p.who.len()).map(|i| join(2, i, Status::Used)).collect(),
        notice: (0..p.who.len()).map(|i| join(4, i, Status::Used)).collect(),
        // What is planned, or no longer in use, is never told as newly cut off.
        cut: (0..p.devs.len())
            .map(|i| match p.devs[i].status {
                Status::Used => join(3, i, Status::Used),
                _ => End::GoesOn,
            })
            .collect(),
    }
}

// ---- the same design for the app ----

fn id(what: char, i: usize) -> Id {
    format!("{what}{i}").as_str().into()
}

fn target(to: To) -> Target {
    match to {
        To::Dev(d) => Target::device(id('d', d)),
        To::Svc(s) => Target::service(id('s', s)),
        To::Net => Target::internet(),
    }
}

fn document(p: &Plan) -> Document {
    let mut doc = Document::new("Made up");
    let layer = doc.layers.at(0).unwrap().id.clone();
    let state = |s: Status| match s {
        Status::Used => None,
        Status::Planned => Some(Lifecycle::Planned),
        Status::Out => Some(Lifecycle::Decommissioned),
    };
    let ports = p.links.len();
    let rack = Rack::new("R1", 48);
    let (rack_id, mut ru) = (rack.id.clone(), 1);
    if p.devs.iter().any(|d| d.rack.is_some()) {
        doc.racks.insert(rack);
    }
    for (i, d) in p.devs.iter().enumerate() {
        let mut own = Device::new(d.kind.clone(), 0., 0., layer.clone());
        (own.id, own.name, own.status) = (id('d', i), format!("d{i}"), state(d.status));
        own.interfaces = Vec::new();
        if d.kind == DeviceType::Ups {
            if d.strip {
                own.look = Some(if d.transfer { "transfer" } else { "strip" }.into());
                (own.rated_amps, own.rated_volts) = (d.rated.map(|w| w / 100.), d.rated.map(|_| 100.));
            } else {
                (own.battery_wh, own.rated_watts) = (d.wh, d.rated);
            }
        } else {
            own.watts = d.watts;
            own.interfaces = (0..ports)
                .map(|n| Interface {
                    id: format!("d{i}p{n}").as_str().into(),
                    ..Interface::new(format!("Port {n}"))
                })
                .collect();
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
    let end =
        |d: usize, n: usize| PortRef { device_id: id('d', d), iface_id: format!("d{d}p{n}").as_str().into() };
    for (n, (a, b, poe, how)) in p.links.iter().enumerate() {
        if matches!(how, How::Link | How::Vpn | How::Both | How::PanelAndLink) {
            let mut link = Link::new(id('d', *a), id('d', *b), layer.clone());
            link.id = id('l', n);
            link.poe = poe.then_some(true);
            link.link_type = (*how == How::Vpn).then(|| "VPN".into());
            if !matches!(how, How::Link | How::Vpn) {
                (link.source_iface_id, link.target_iface_id) =
                    (Some(end(*a, n).iface_id), Some(end(*b, n).iface_id));
            }
            doc.links.insert(link);
        }
        match how {
            How::Link | How::Vpn => {}
            How::Cable | How::Both => {
                drop(doc.rack_cables.insert(RackCable::new(end(*a, n), end(*b, n), "#000000")))
            }
            How::Panel | How::PanelAndLink => {
                let mut panel = Device::new(DeviceType::PatchPanel, 0., 0., layer.clone());
                (panel.id, panel.name) = (id('q', n), format!("Panel {n}"));
                let port = |own: &str, far: &str| Interface {
                    id: own.into(),
                    through_to: Some(far.into()),
                    ..Interface::new(own)
                };
                panel.interfaces = vec![port("front", "back"), port("back", "front")];
                let at = |face: &str| PortRef { device_id: id('q', n), iface_id: face.into() };
                doc.devices.insert(panel);
                doc.rack_cables.insert(RackCable::new(end(*a, n), at("front"), "#000000"));
                doc.rack_cables.insert(RackCable::new(at("back"), end(*b, n), "#000000"));
            }
        }
    }
    for (n, (d, into)) in p.plugs.iter().enumerate() {
        let mut plug = Plug::new(id('d', *d), into.map(|i| id('d', i)));
        plug.id = id('c', n);
        doc.plugs.insert(plug);
    }
    let needs = |all: &[Want]| -> Vec<Need> {
        let one = |w: &Want| Need {
            at_least: (w.least > 1).then_some(w.least as u32),
            optional: w.optional.then_some(true),
            role: w.any.is_empty().then(|| "something".into()),
            ..Need::new(w.any.iter().map(|t| target(*t)))
        };
        all.iter().map(one).collect()
    };
    for (i, s) in p.svcs.iter().enumerate() {
        doc.services.insert(Service {
            id: id('s', i),
            runs_on: s.hosts.iter().map(|t| target(*t)).collect(),
            needs: needs(&s.needs)
                .into_iter()
                .chain(s.guesses.iter().map(|t| Need { suggested: Some(true), ..Need::new([target(*t)]) }))
                .collect(),
            data_on: s.data.iter().map(|t| target(*t)).collect(),
            through_id: s.through.map(|t| id('s', t)),
            reach: s.through.map(|_| Reach::Open),
            status: state(s.status),
            ..Service::new(format!("s{i}"))
        });
    }
    for (i, w) in p.who.iter().enumerate() {
        doc.people.insert(Person {
            id: id('p', i),
            devices: w.at.iter().map(|d| id('d', *d)).collect(),
            needs: needs(&w.needs),
            ..Person::new(format!("p{i}"), PersonKind::Person)
        });
    }
    doc
}

fn keys(b: &Broken) -> Vec<Key> {
    let mut out = Vec::new();
    out.extend(b.mains.then_some(Key::Mains));
    out.extend(b.net.then_some(Key::Internet));
    out.extend(b.dev.iter().map(|d| Key::Device(id('d', *d))));
    out.extend(b.svc.iter().map(|s| Key::Service(id('s', *s))));
    out
}

/// The parts as the app gives them. The one place to change when it does.
fn said_parts(falls: &nexmap_running::falls::Falls, id_of: &dyn Fn(usize) -> Id) -> Parts {
    use nexmap_running::falls::When;
    let place = |thing: &usize| id_of(*thing).as_str()[1..].parse::<usize>().expect("a number");
    let part = |part: &Vec<usize>| {
        let mut own: Vec<usize> = part.iter().map(place).collect();
        own.sort_unstable();
        own
    };
    let split = |s: &nexmap_running::falls::Split| Split {
        when: match s.when {
            When::AtOnce => Moment::AtOnce,
            When::Later(t) => Moment::Later(t.map(f64::from)),
            When::NotKnown => Moment::NotKnown,
        },
        parts: s.parts.as_ref().map(|all| {
            let mut all: Vec<Vec<usize>> = all.iter().map(part).collect();
            all.sort();
            all
        }),
        online: s.online,
        why: s
            .why
            .into_iter()
            .map(|w| match w {
                nexmap_running::falls::Open::Link => Open::Link,
                nexmap_running::falls::Open::Load => Open::Load,
                nexmap_running::falls::Open::Battery => Open::Battery,
            })
            .collect(),
    };
    Parts {
        first: falls.first.iter().map(split).collect(),
        more: if falls.is_none() { Some(false) } else { falls.more },
        is_open: falls.is_open,
    }
}

/// What the app says. This is the one place to change when it has a third answer.
fn app(p: &Plan, design: &Design, b: &Broken) -> Option<Ends> {
    let ask = Ask::new(design, &keys(b))?;
    let is_open = |i: usize| ask.unknown.iter().any(|u| u.0 == i);
    let is_perhaps = |i: usize| ask.perhaps.iter().any(|u| u.0 == i);
    let end = |key: Key| match design.at(&key) {
        Some(i) if design.is_off(i) => End::Off,
        Some(i) if is_open(i) => End::NotKnown,
        Some(i) if ask.end(i) == nexmap_running::lasts::SOMETIME => End::Later,
        Some(i) if ask.end(i).is_finite() => End::Stops(f64::from(ask.end(i))),
        _ => End::GoesOn,
    };
    // A way out that is left alone is cut off here, and has a place of its own in the app. When it
    // is alone is compared as for all others, and that nothing else is in that place by itself.
    let alone = |at: usize| ask.alone.iter().find(|own| own.1 == at).map(|own| own.0);
    let cut = |i: usize| match design.at(&Key::Device(id('d', i))) {
        Some(at) if alone(at).is_some() => match alone(at).flatten() {
            Some(nexmap_running::lasts::SOMETIME) => End::Later,
            Some(minute) => End::Stops(f64::from(minute)),
            None => End::NotKnown,
        },
        Some(at) if ask.cut.contains(&at) || ask.offline.contains(&at) => End::Stops(0.),
        Some(at) => match ask.cut_later.iter().find(|c| c.1 == at) {
            Some((minute, _)) if *minute == nexmap_running::lasts::SOMETIME => End::Later,
            Some((minute, _)) => End::Stops(f64::from(*minute)),
            None if is_perhaps(at) => End::NotKnown,
            None => End::GoesOn,
        },
        _ => End::GoesOn,
    };
    let notice = |i: usize| match design.at(&Key::Person(id('p', i))) {
        Some(at) if design.is_off(at) => End::Off,
        Some(at) if ask.cut_at(at) == Some(nexmap_running::lasts::SOMETIME) => End::Later,
        Some(at) if ask.cut_at(at).is_some() => {
            ask.cut_at(at).map_or(End::GoesOn, |t| End::Stops(f64::from(t)))
        }
        Some(at) if ask.end(at).is_finite() => end(Key::Person(id('p', i))),
        Some(at) if is_open(at) || is_perhaps(at) => End::NotKnown,
        _ => End::GoesOn,
    };
    let word = |i: usize| match design.at(&Key::Device(id('d', i))) {
        Some(at) if ask.offline.contains(&at) => Some(true),
        Some(at) if ask.cut.contains(&at) || alone(at) == Some(Some(0.)) => Some(false),
        _ => None,
    };
    let exits = strays::exits(p);
    // With a second way and something that is not there, a network may count as one with a line or as
    // one without. Which word is right hangs on that, and when it happens does not.
    let own_way = |d: usize| second::has_own_way(&as_built(p), d);
    let is_either = p.devs.iter().any(|d| d.status != Status::Used)
        && p.devs.iter().any(|d| second::hands_on(&d.kind) || d.kind == DeviceType::CellularRouter);
    let is_misplaced = |i: &usize| {
        if is_either {
            return false;
        }
        let Some(at) = design.at(&Key::Device(id('d', *i))) else { return false };
        let is_told = ask.cut.contains(&at)
            || ask.offline.contains(&at)
            || ask.cut_later.iter().any(|own| own.1 == at)
            || is_perhaps(at);
        // Beside a line it has a way of its own as others have the line, and may lose it like them.
        let is_lone = exits[*i] && !own_way(*i);
        if is_lone { is_told } else { alone(at).is_some() }
    };
    Some(Ends {
        misplaced: (0..p.devs.len()).filter(is_misplaced).collect(),
        offline: (0..p.devs.len()).map(word).collect(),
        parts: said_parts(&ask.falls, &|t| design.things[t].key.device().expect("a device").clone()),
        dev: (0..p.devs.len()).map(|i| end(Key::Device(id('d', i)))).collect(),
        svc: (0..p.svcs.len()).map(|i| end(Key::Service(id('s', i)))).collect(),
        who: (0..p.who.len()).map(|i| end(Key::Person(id('p', i)))).collect(),
        notice: (0..p.who.len()).map(notice).collect(),
        cut: (0..p.devs.len()).map(cut).collect(),
    })
}

/// What the random designs have besides the plain things.
#[derive(Clone, Copy, Debug, Default)]
struct Has {
    cables: bool,
    transfer: bool,
    sites: bool,
    ratings: bool,
    unknown_watts: bool,
    unknown_battery: bool,
    status: bool,
    through: bool,
    data: bool,
    gaps: bool,
    guesses: bool,
    /// People at no device.
    anywhere: bool,
    /// Power in a rack, by the feeds alone.
    racks: bool,
    /// Somebody else's machines, or the internet drawn as one.
    clouds: bool,
    /// The same with everything else that stands for something at a provider.
    providers: bool,
    /// One to three networks, long enough to fall into parts, and again when a battery is empty.
    long: bool,
    /// No line to the internet is drawn, but maybe another way out, or none.
    lineless: bool,
    /// Other ways to the internet: modems, ONTs, satellite terminals and cellular routers.
    second: bool,
    /// Some of the links are a VPN.
    vpn: bool,
    /// Everything has its place and its cable.
    placed: bool,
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

fn wants(dice: &mut Dice, all: &[To], has: Has) -> Vec<Want> {
    (0..dice.roll(3))
        .map(|_| {
            let mut any: Vec<To> = Vec::new();
            for _ in 0..1 + dice.roll(3) {
                let one = dice.pick(all);
                if !any.contains(&one) {
                    any.push(one);
                }
            }
            if has.gaps && dice.one_in(6) {
                any.clear();
            }
            let least = if any.len() > 1 && dice.one_in(3) { 2 } else { 1 };
            Want { any, least, optional: dice.one_in(6) }
        })
        .collect()
}

/// Laptops in rows with a switch between them here and there, some on a battery.
fn long(dice: &mut Dice, has: Has) -> Plan {
    use DeviceType::*;
    let mut p = Plan::default();
    for _ in 0..1 + dice.roll(3) {
        let start = p.devs.len();
        for n in 0..5 + dice.roll(6) {
            let at = p.devs.len();
            let kind = match n % 3 {
                2 => Switch,
                1 if has.providers && dice.one_in(3) => dice.pick(&AT_A_PROVIDER),
                1 if has.clouds && dice.one_in(3) => Cloud,
                _ => dice.pick(&[Laptop, Laptop, Laptop, Server, Isp]),
            };
            let is_open = has.unknown_watts && dice.one_in(6);
            p.devs.push(Dev {
                watts: (!is_open).then(|| dice.pick(&[10., 50., 200.])),
                status: if has.status && dice.one_in(10) { Status::Planned } else { Status::Used },
                ..own(kind.clone())
            });
            if kind == Isp || is_cloud(&p.devs[at]) {
                p.devs[at].watts = Some(0.);
            }
            // Mostly in a row, now and then with a branch or a second way.
            if at > start {
                let to = if dice.one_in(4) { start + dice.roll(at - start) } else { at - 1 };
                let how = |dice: &mut Dice| match dice.roll(3) {
                    0 if has.cables => How::Cable,
                    _ => How::Link,
                };
                p.links.push((to, at, false, how(dice)));
                let other = start + dice.roll(at - start);
                if other != to && dice.one_in(8) {
                    p.links.push((other, at, false, how(dice)));
                }
            }
        }
        for d in (start..p.devs.len()).filter(|d| p.devs[*d].kind == Switch).collect::<Vec<_>>() {
            if dice.one_in(2) {
                let ups = p.devs.len();
                let known = !(has.unknown_battery && dice.one_in(3));
                let rated = (has.ratings && dice.one_in(2)).then(|| dice.pick(&[60., 150., 250.]));
                p.devs.push(Dev { wh: known.then(|| dice.pick(&[40., 100., 333.])), rated, ..own(Ups) });
                p.plugs.push((d, Some(ups)));
            }
        }
    }
    let seats: Vec<usize> = (0..p.devs.len()).filter(|d| is_ours(&p, *d)).collect();
    p.who = (0..dice.roll(3)).map(|_| Who { at: vec![dice.pick(&seats)], needs: vec![] }).collect();
    p
}

/// Whether all of it is only a plan: no device of ours is in use, and one is planned. Where there is
/// no device of ours, the services say it in the same way.
fn is_all_planned(p: &Plan) -> bool {
    let is_ours = |d: &&Dev| d.kind != DeviceType::Isp && !is_cloud(d);
    let mut own: Vec<Status> = p.devs.iter().filter(is_ours).map(|d| d.status).collect();
    if own.is_empty() {
        own = p.svcs.iter().map(|s| s.status).collect();
    }
    own.contains(&Status::Planned) && !own.contains(&Status::Used)
}

/// The design that is answered for: a plan is taken as built, with all that is planned in it. What
/// is out of use stays that.
fn as_built(p: &Plan) -> Plan {
    let mut out = p.clone();
    if is_all_planned(p) {
        let all =
            out.devs.iter_mut().map(|d| &mut d.status).chain(out.svcs.iter_mut().map(|s| &mut s.status));
        all.filter(|s| **s == Status::Planned).for_each(|s| *s = Status::Used);
    }
    out
}

fn random(dice: &mut Dice, has: Has) -> Plan {
    use DeviceType::*;
    if has.long {
        return long(dice, has);
    }
    let mut p = Plan::default();
    let mut kinds = vec![
        Server,
        Server,
        Switch,
        Switch,
        Router,
        Isp,
        AccessPoint,
        Laptop,
        EndUser,
        Nas,
        Ups,
        Ups,
        Ups,
        Firewall,
    ];
    if has.clouds {
        kinds.extend([Cloud, Cloud]);
    }
    if has.providers {
        kinds.extend(AT_A_PROVIDER);
    }
    if has.second {
        kinds.extend([Modem, Ont, MediaConverter, SatelliteTerminal, SatelliteTerminal, CellularRouter]);
    }
    if has.lineless {
        kinds.retain(|k| !matches!(k, Isp | Router | Firewall));
        // Half of them have a router or something like it.
        if dice.one_in(2) {
            kinds.extend([Router, Firewall, LoadBalancer]);
        }
    }
    let status = |dice: &mut Dice| match dice.roll(7) {
        0 if has.status => Status::Planned,
        1 if has.status => Status::Out,
        _ => Status::Used,
    };
    for _ in 0..3 + dice.roll(8) {
        let kind = dice.pick(&kinds);
        let power = kind == Ups;
        let strip = power && dice.one_in(2);
        let transfer = strip && has.transfer && dice.one_in(2);
        let known = !(has.unknown_battery && dice.one_in(2));
        let watts = (!(has.unknown_watts && dice.one_in(3))).then(|| dice.pick(&[10., 50., 200.]));
        let racked =
            has.racks && matches!(kind, Server | Switch | Nas | Ups | Router) && !transfer && !dice.one_in(4);
        let feed = if racked { dice.roll(if power { 2 } else { 3 }) as u8 } else { 0 };
        // One strip and one UPS for each feed, so that it is plain which one it is.
        let there = |d: &Dev| d.kind == Ups && d.strip == strip && d.rack == Some(feed);
        let rack = (racked && !(power && p.devs.iter().any(there))).then_some(feed);
        p.devs.push(Dev {
            rack,
            strip,
            transfer,
            wh: (power && !strip && known).then(|| dice.pick(&[40., 100., 333.])),
            watts: if power || kind == Isp || AT_A_PROVIDER.contains(&kind) { Some(0.) } else { watts },
            rated: (power && has.ratings && !dice.one_in(3)).then(|| dice.pick(&[40., 150., 1000.])),
            status: status(dice),
            kind,
        });
    }
    let n = p.devs.len();
    let half = |d: usize| has.sites && d >= n / 2;
    let can = |d: &Dev| d.kind != Ups;
    let join = |p: &mut Plan, dice: &mut Dice, a: usize, b: usize| {
        let there = p.links.iter().any(|l| (l.0, l.1) == (a, b) || (l.0, l.1) == (b, a));
        if a != b && can(&p.devs[a]) && can(&p.devs[b]) && !there {
            let how = match dice.roll(10) {
                0 | 1 if has.cables => How::Cable,
                2 | 3 if has.cables => How::Both,
                4 if has.cables => How::Panel,
                5 if has.cables => How::PanelAndLink,
                6 | 7 if has.vpn => How::Vpn,
                _ => How::Link,
            };
            // Only a link says that it carries power.
            let poe = matches!(how, How::Link | How::Both) && dice.one_in(8);
            p.links.push((a, b, poe, how));
        }
    };
    for _ in 0..dice.roll(2 * n) {
        let (a, b) = (dice.roll(n), dice.roll(n));
        if half(a) == half(b) || dice.one_in(12) {
            join(&mut p, dice, a, b);
        }
    }
    if has.placed {
        if !(0..p.devs.len()).any(|d| is_line(&p, d)) {
            p.devs.push(Dev {
                rack: None,
                kind: Isp,
                strip: false,
                transfer: false,
                wh: None,
                watts: Some(0.),
                rated: None,
                status: Status::Used,
            });
        }
        let n = p.devs.len();
        let net: Vec<usize> = (0..n).filter(|d| can(&p.devs[*d])).collect();
        for two in net.windows(2) {
            join(&mut p, dice, two[0], two[1]);
        }
    }
    let n = p.devs.len();
    for d in 1..n {
        if p.devs[d].kind == Isp
            || is_cloud(&p.devs[d])
            || p.devs[d].rack.is_some() && (p.devs[d].kind == Ups || !dice.one_in(6))
            || dice.one_in(3) && !p.devs[d].transfer
        {
            continue;
        }
        for _ in 0..if p.devs[d].transfer { 2 } else { 1 + dice.roll(2) } {
            let into = dice.roll(d);
            let into = (p.devs[into].kind == Ups).then_some(into);
            if !p.plugs.contains(&(d, into)) {
                p.plugs.push((d, into));
            }
        }
    }
    let count = dice.roll(8);
    let mut all: Vec<To> = (0..n).filter(|d| can(&p.devs[*d])).map(To::Dev).collect();
    let machines = all.clone();
    all.extend((0..count).map(To::Svc));
    all.extend([To::Net, To::Net]);
    for i in 0..count {
        let mut s = Svc { status: status(dice), ..Svc::default() };
        for _ in 0..[usize::from(has.placed), 1, 1, 1, 1, 2][dice.roll(6)] {
            let one = match dice.roll(5) {
                0 => To::Net,
                1 if i > 0 => To::Svc(dice.roll(i)),
                _ if machines.is_empty() => To::Net,
                _ => dice.pick(&machines),
            };
            if !s.hosts.contains(&one) {
                s.hosts.push(one);
            }
        }
        s.needs = wants(dice, &all, has);
        for w in &mut s.needs {
            let had = w.any.len();
            w.any.retain(|t| *t != To::Svc(i));
            if had > 0 && w.any.is_empty() {
                w.optional = true;
            }
        }
        s.needs.retain(|w| !(w.any.is_empty() && w.optional));
        if has.data && dice.one_in(3) {
            for _ in 0..1 + dice.roll(2) {
                let one = dice.pick(&all);
                if one != To::Svc(i) && one != To::Net && !s.data.contains(&one) {
                    s.data.push(one);
                }
            }
        }
        if has.guesses && dice.one_in(2) {
            s.guesses = vec![dice.pick(&all)];
            s.guesses.retain(|t| *t != To::Svc(i));
        }
        if has.through && count > 1 && dice.one_in(3) {
            s.through = Some(dice.roll(count)).filter(|t| *t != i);
        }
        if has.placed && s.hosts.is_empty() {
            s.hosts.push(To::Net);
        }
        p.svcs.push(s);
    }
    for _ in 0..dice.roll(4) {
        let mut at = Vec::new();
        for _ in 0..usize::from(has.placed) + dice.roll(3) {
            let d = dice.roll(n);
            if can(&p.devs[d]) && !at.contains(&d) {
                at.push(d);
            }
        }
        if has.placed && at.is_empty() {
            at.push(n - 1);
            at.retain(|d| can(&p.devs[*d]));
            if at.is_empty() {
                continue;
            }
        }
        if has.anywhere && dice.one_in(2) {
            at.clear();
        }
        p.who.push(Who { at, needs: wants(dice, &all, has) });
    }
    p
}

/// The smallest design that still has something wrong with it.
fn smallest(p: &Plan, is_bad: &dyn Fn(&Plan) -> bool) -> Plan {
    let mut p = p.clone();
    while let Some(next) = smaller(&p).into_iter().find(is_bad) {
        p = next;
    }
    p
}

/// All the ways to make a design a little smaller.
fn smaller(p: &Plan) -> Vec<Plan> {
    let mut out = Vec::new();
    let fix = |t: &To, gone: To| match (*t, gone) {
        (t, g) if t == g => None,
        (To::Dev(a), To::Dev(g)) if a > g => Some(To::Dev(a - 1)),
        (To::Svc(a), To::Svc(g)) if a > g => Some(To::Svc(a - 1)),
        (t, _) => Some(t),
    };
    let strip = |p: &mut Plan, gone: To| {
        let list = |all: &Vec<To>| all.iter().filter_map(|t| fix(t, gone)).collect::<Vec<To>>();
        let mend = |needs: &mut Vec<Want>| {
            needs.retain_mut(|w| {
                let had = w.any.len();
                w.any = list(&w.any);
                w.least = w.least.min(w.any.len().max(1));
                had == 0 || !w.any.is_empty()
            });
        };
        for s in &mut p.svcs {
            (s.hosts, s.data) = (list(&s.hosts), list(&s.data));
            s.guesses = list(&s.guesses);
            mend(&mut s.needs);
            s.through = s.through.and_then(|t| match fix(&To::Svc(t), gone) {
                Some(To::Svc(t)) => Some(t),
                _ => None,
            });
        }
        p.who.iter_mut().for_each(|w| mend(&mut w.needs));
    };
    let mut with = |change: &dyn Fn(&mut Plan)| {
        let mut q = p.clone();
        change(&mut q);
        out.push(q);
    };
    for d in 0..p.devs.len() {
        with(&|q| {
            q.devs.remove(d);
            let to = |x: usize| if x > d { x - 1 } else { x };
            q.links.retain(|l| l.0 != d && l.1 != d);
            q.links.iter_mut().for_each(|l| (l.0, l.1) = (to(l.0), to(l.1)));
            q.plugs.retain(|c| c.0 != d && c.1 != Some(d));
            q.plugs.iter_mut().for_each(|c| *c = (to(c.0), c.1.map(to)));
            q.who.iter_mut().for_each(|w| w.at = w.at.iter().filter(|x| **x != d).map(|x| to(*x)).collect());
            strip(q, To::Dev(d));
        });
        if p.devs[d].status != Status::Used {
            with(&|q| q.devs[d].status = Status::Used);
        }
        if p.devs[d].rack.is_some() {
            with(&|q| q.devs[d].rack = None);
        }
        if p.devs[d].rated.is_some() {
            with(&|q| q.devs[d].rated = None);
        }
    }
    for s in 0..p.svcs.len() {
        with(&|q| {
            q.svcs.remove(s);
            strip(q, To::Svc(s));
        });
        let own = &p.svcs[s];
        if own.status != Status::Used {
            with(&|q| q.svcs[s].status = Status::Used);
        }
        if !own.guesses.is_empty() {
            with(&|q| q.svcs[s].guesses.clear());
        }
        if own.through.is_some() {
            with(&|q| q.svcs[s].through = None);
        }
        (0..own.hosts.len()).for_each(|h| {
            with(&|q| {
                let _ = q.svcs[s].hosts.remove(h);
            })
        });
        (0..own.data.len()).for_each(|h| {
            with(&|q| {
                let _ = q.svcs[s].data.remove(h);
            })
        });
        for n in 0..own.needs.len() {
            with(&|q| {
                let _ = q.svcs[s].needs.remove(n);
            });
            if own.needs[n].any.len() > 1 {
                (0..own.needs[n].any.len()).for_each(|a| {
                    with(&|q| {
                        let _ = q.svcs[s].needs[n].any.remove(a);
                    })
                });
            }
        }
    }
    for i in 0..p.who.len() {
        with(&|q| {
            let _ = q.who.remove(i);
        });
        (0..p.who[i].at.len()).for_each(|h| {
            with(&|q| {
                let _ = q.who[i].at.remove(h);
            })
        });
        (0..p.who[i].needs.len()).for_each(|h| {
            with(&|q| {
                let _ = q.who[i].needs.remove(h);
            })
        });
    }
    for i in 0..p.links.len() {
        with(&|q| {
            let _ = q.links.remove(i);
        });
        if p.links[i].3 != How::Link {
            with(&|q| q.links[i].3 = How::Link);
        }
    }
    (0..p.plugs.len()).for_each(|i| {
        with(&|q| {
            let _ = q.plugs.remove(i);
        })
    });
    out
}

fn questions(p: &Plan, dice: &mut Dice) -> Vec<Broken> {
    let none = Broken::default();
    let mut out = vec![Broken { mains: true, ..none.clone() }, Broken { net: true, ..none.clone() }];
    let is_there = |s: Status| s != Status::Out;
    out.extend(
        (0..p.devs.len())
            .filter(|d| is_there(p.devs[*d].status))
            .map(|d| Broken { dev: vec![d], ..none.clone() }),
    );
    out.extend(
        (0..p.svcs.len())
            .filter(|s| is_there(p.svcs[*s].status))
            .map(|s| Broken { svc: vec![s], ..none.clone() }),
    );
    let (a, b) = (dice.roll(p.devs.len()), dice.roll(p.devs.len()));
    if a != b {
        out.push(Broken { dev: vec![a, b], ..none.clone() });
    }
    out.push(Broken { mains: true, dev: vec![a], ..none });
    out
}

fn word(e: End) -> &'static str {
    match e {
        End::GoesOn => "goes on",
        End::Stops(t) if t < 0.05 => "stops at once",
        End::Stops(_) => "stops later",
        End::Later => "stops, time unknown",
        End::NotKnown => "not known",
        End::Off => "off before",
    }
}

fn is_same(a: End, b: End) -> bool {
    match (a, b) {
        (End::Stops(a), End::Stops(b)) => (a - b).abs() < 0.2 + 0.01 * a.max(b),
        _ => word(a) == word(b),
    }
}

/// The app may say that it does not know when, and never a time that is not known.
fn is_fine(said: End, own: End) -> bool {
    is_same(said, own) || said == End::Later && matches!(own, End::Stops(t) if t > 0.05)
}

/// The same with the parts. In which order the networks are told does not matter.
fn is_fine_parts(said: &Parts, own: &Parts) -> bool {
    let is_fine = |a: &Split, t: &Split| {
        let when = match (a.when, t.when) {
            (Moment::Later(None), Moment::Later(_)) => true,
            (Moment::Later(Some(a)), Moment::Later(Some(t))) => is_same(End::Stops(a), End::Stops(t)),
            (a, t) => a == t,
        };
        let why = t.parts.is_some() || !a.why.is_empty() && (t.why.len() > 1 || a.why == t.why);
        when && why && a.parts == t.parts && (t.online.is_none() || t.parts.is_none() || a.online == t.online)
    };
    let mut left: Vec<&Split> = own.first.iter().collect();
    let all = said.first.iter().all(|a| {
        let at = left.iter().position(|t| is_fine(a, t));
        at.map(|at| left.remove(at)).is_some()
    });
    own.is_open || all && left.is_empty() && (own.more.is_none() || said.more == own.more)
}

/// What is wrong with the parts: they themselves, or only why something of them is not known.
fn wrong_parts(said: &Parts, own: &Parts) -> Option<&'static str> {
    // As if any reason was right, and one was given.
    let bare = |parts: &Parts| {
        let any = vec![Open::Link, Open::Load];
        let first = parts.first.iter().map(|s| Split { why: any.clone(), ..s.clone() });
        Parts { first: first.collect(), ..parts.clone() }
    };
    match is_fine_parts(said, own) {
        true => None,
        false if is_fine_parts(&bare(said), &bare(own)) => Some("reason"),
        false => Some("parts"),
    }
}

/// All that differs: who, what the app says, and what is true.
fn differ(p: &Plan, b: &Broken) -> Vec<(String, End, End)> {
    let design = Design::new(&document(p));
    let p = &as_built(p);
    match app(p, &design, b) {
        Some(said) => against(p, b, &said, &truth(p, b)),
        None => Vec::new(),
    }
}

/// The same for an answer and what is true.
fn against(p: &Plan, b: &Broken, said: &Ends, own: &Ends) -> Vec<(String, End, End)> {
    let mut out = Vec::new();
    let mut row = |what: &str, a: &[End], t: &[End], skip: &dyn Fn(usize) -> bool| {
        for i in (0..a.len()).filter(|i| !skip(*i) && !is_fine(a[*i], t[*i])) {
            out.push((format!("{what}{i}"), a[i], t[i]));
        }
    };
    let skip_d = |i: usize| b.dev.contains(&i) || b.net && is_line(p, i);
    row("d", &said.dev, &own.dev, &skip_d);
    row("s", &said.svc, &own.svc, &|i| {
        b.svc.contains(&i) || b.net && p.svcs[i].hosts.first() == Some(&To::Net)
    });
    row("p", &said.who, &own.who, &|_| false);
    row("alone d", &vec![End::Off; said.misplaced.len()], &vec![End::GoesOn; said.misplaced.len()], &|_| {
        false
    });
    // Whether they notice, and when.
    row("notices p", &said.notice, &own.notice, &|_| false);
    let gone = |e: End| matches!(e, End::Stops(_) | End::Later);
    // The two words for what is cut off at once.
    for i in (0..said.cut.len()).filter(|i| !skip_d(*i)) {
        if let (Some(a), Some(t)) = (said.offline[i], own.offline[i])
            && a != t
        {
            let end = |is_offline| if is_offline { End::GoesOn } else { End::Stops(0.) };
            out.push((format!("word d{i}"), end(a), end(t)));
        }
    }
    if let Some(what) = wrong_parts(&said.parts, &own.parts) {
        let end = |parts: &Parts| match parts.first.iter().find(|s| s.when != Moment::NotKnown) {
            None if parts.first.is_empty() => End::GoesOn,
            None => End::NotKnown,
            Some(Split { when: Moment::AtOnce, .. }) => End::Stops(0.),
            Some(Split { when: Moment::Later(Some(t)), .. }) => End::Stops(*t),
            Some(_) => End::Later,
        };
        out.push((format!("x {what} {:?} / {:?}", said.parts, own.parts), end(&said.parts), end(&own.parts)));
    }
    // Cut off when a battery is empty, for what does not stop itself.
    let later = |e: End| gone(e) && !matches!(e, End::Stops(t) if t < 0.05);
    for i in (0..said.cut.len()).filter(|i| !skip_d(*i) && own.dev[*i] == End::GoesOn) {
        let (a, t) = (said.cut[i], own.cut[i]);
        let open = matches!(t, End::NotKnown | End::Off);
        if p.devs[i].kind != DeviceType::Ups && !open && (later(a) || later(t)) && !is_fine(a, t) {
            out.push((format!("later d{i}"), a, t));
        }
    }
    // Cut off or not, by a link that is drawn and not cabled: that has to be said.
    for i in (0..said.cut.len()).filter(|i| !skip_d(*i) && own.dev[*i] == End::GoesOn) {
        if own.cut[i] == End::NotKnown && p.devs[i].kind != DeviceType::Ups && said.cut[i] != End::NotKnown {
            out.push((format!("open d{i}"), said.cut[i], own.cut[i]));
        }
    }
    // Nor may it be left open where it is known.
    for i in (0..said.cut.len()).filter(|i| !skip_d(*i) && said.cut[*i] == End::NotKnown) {
        if !matches!(own.cut[i], End::NotKnown | End::Off) {
            out.push((format!("unsure d{i}"), said.cut[i], own.cut[i]));
        }
    }
    // Cut off at the first moment.
    let now = |e: End| matches!(e, End::Stops(t) if t < 0.05);
    for i in (0..said.cut.len()).filter(|i| !skip_d(*i)) {
        let is_there = p.devs[i].kind != DeviceType::Ups;
        if is_there
            && now(said.cut[i]) != now(own.cut[i])
            && own.cut[i] != End::NotKnown
            && own.cut[i] != End::Off
        {
            out.push((format!("cut d{i}"), said.cut[i], own.cut[i]));
        }
    }
    out
}

type Kinds = std::collections::BTreeMap<String, (usize, String)>;

/// Whether everything has its place and its cable, and there is a way out.
fn is_placed(p: &Plan) -> bool {
    let none = Broken::default();
    let w = World::of(true, true, true);
    let c = Calc::new(p, &none, w);
    let g = c.groups(&vec![true; p.devs.len()]);
    let net: Vec<usize> = (0..p.devs.len()).filter(|d| p.devs[*d].kind != DeviceType::Ups).collect();
    net.iter().any(|d| is_line(p, *d))
        && net.iter().all(|d| g[*d] == g[net[0]])
        && p.svcs.iter().all(|s| !s.hosts.is_empty())
}

/// Counts the differences by what they are, with the smallest design for each.
fn compare(has: Has, rounds: usize, seed: u64) -> (usize, usize, usize, Kinds) {
    let mut dice = Dice(seed);
    let (mut asked, mut answers, mut wrong, mut kinds) = (0, 0, 0, Kinds::new());
    let name = |(who, a, t): &(String, End, End)| {
        let what = match who.as_str() {
            w if w.starts_with("alone") => "left alone or cut off",
            w if w.starts_with("cut") => "cut",
            w if w.starts_with("open") => "cut off or not",
            w if w.starts_with("later") => "cut later",
            w if w.starts_with("word") => "without internet (goes on) or cut off (stops)",
            w if w.starts_with("x parts") => "parts",
            w if w.starts_with("x reason") => "reason why parts are open",
            w if w.starts_with("unsure") => "needlessly not sure what is cut off",
            w if w.starts_with("notices") => "notices",
            w if w.starts_with('d') => "device",
            w if w.starts_with('s') => "service",
            _ => "person",
        };
        format!("{what}: app {}, plainly {}", word(*a), word(*t))
    };
    for _ in 0..rounds {
        let p = random(&mut dice, has);
        for b in questions(&p, &mut dice) {
            asked += 1;
            answers += p.devs.len() + p.svcs.len() + p.who.len();
            for d in differ(&p, &b) {
                wrong += 1;
                let what = name(&d);
                let new = !kinds.contains_key(&what);
                let entry = kinds.entry(what.clone()).or_default();
                entry.0 += 1;
                if new {
                    let bad = |q: &Plan| -> Option<(Broken, String)> {
                        if q.devs.is_empty() || has.placed && !is_placed(q) {
                            return None;
                        }
                        let mut same = Dice(5);
                        questions(q, &mut same).into_iter().find_map(|b| {
                            let d = differ(q, &b).into_iter().find(|d| name(d) == what)?;
                            Some((b, format!("{} app {:?} plainly {:?}", d.0, d.1, d.2)))
                        })
                    };
                    let mut q = p.clone();
                    while let Some(next) = smaller(&q).into_iter().find(|q| bad(q).is_some()) {
                        q = next;
                    }
                    if let Some((b, words)) = bad(&q) {
                        entry.1 = format!("{words}, asked {:?}\n      {}", keys(&b), tell(&q));
                    }
                }
            }
        }
    }
    (asked, answers, wrong, kinds)
}

fn tell(p: &Plan) -> String {
    let devs = p.devs.iter().enumerate().map(|(i, d)| {
        let kind = if d.transfer {
            "transfer switch".into()
        } else if d.strip {
            "strip".into()
        } else {
            d.kind.to_string()
        };
        format!(
            "d{i}={kind}{}{}{}{}",
            d.watts.map_or(" ?W".into(), |w| if w > 0. { format!(" {w}W") } else { String::new() }),
            d.wh.map_or(String::new(), |w| format!(" {w}Wh")),
            d.rated.map_or(String::new(), |w| format!(" rated {w}"))
                + &d.rack
                    .map_or(String::new(), |f| format!(" in the rack on {}", ["A", "B", "both"][f as usize])),
            if d.status == Status::Used { String::new() } else { format!(" {:?}", d.status) }
        )
    });
    format!(
        "{}\n      ways {:?} plugs {:?}\n      services {:?}\n      people {:?}",
        devs.collect::<Vec<_>>().join(", "),
        p.links,
        p.plugs,
        p.svcs,
        p.who
    )
}

fn rounds(usual: usize) -> usize {
    std::env::var("ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(usual)
}

/// `SEED` for other designs than the usual ones.
fn seed() -> u64 {
    std::env::var("SEED")
        .ok()
        .and_then(|n| n.parse().ok())
        .filter(|n| *n > 0)
        .unwrap_or(0x9e37_79b9_7f4a_7c15)
}

const PLAIN: Has = Has {
    cables: false,
    transfer: false,
    sites: false,
    ratings: false,
    unknown_watts: false,
    unknown_battery: false,
    status: false,
    through: false,
    data: false,
    gaps: false,
    guesses: false,
    anywhere: false,
    racks: false,
    clouds: false,
    providers: false,
    long: false,
    lineless: false,
    second: false,
    vpn: false,
    placed: true,
};

#[test]
fn three_answers() {
    in_every_group(false);
}

/// The same with everything that stands for something at a provider.
#[test]
fn at_a_provider() {
    in_every_group(true);
}

fn groups() -> Vec<(&'static str, Has)> {
    vec![
        ("all recorded", PLAIN),
        ("no place or cable", Has { placed: false, ..PLAIN }),
        ("rack cables", Has { cables: true, ..PLAIN }),
        ("transfer switches", Has { transfer: true, ..PLAIN }),
        ("two sites", Has { sites: true, placed: false, ..PLAIN }),
        ("ratings", Has { ratings: true, ..PLAIN }),
        ("unknown loads", Has { unknown_watts: true, ..PLAIN }),
        ("unknown loads and ratings", Has { unknown_watts: true, ratings: true, ..PLAIN }),
        ("unknown batteries", Has { unknown_battery: true, ..PLAIN }),
        ("planned and out of use", Has { status: true, ..PLAIN }),
        ("open through", Has { through: true, ..PLAIN }),
        ("data kept on", Has { data: true, ..PLAIN }),
        ("gaps", Has { gaps: true, ..PLAIN }),
        ("people at no device", Has { anywhere: true, ..PLAIN }),
        ("power in a rack", Has { racks: true, ..PLAIN }),
        ("power in a rack, loose ends", Has { racks: true, placed: false, ..PLAIN }),
        ("proposed needs", Has { guesses: true, ..PLAIN }),
        (
            "everything",
            Has {
                cables: true,
                transfer: true,
                sites: true,
                ratings: true,
                unknown_watts: true,
                unknown_battery: true,
                status: true,
                through: true,
                data: true,
                gaps: true,
                guesses: true,
                anywhere: true,
                racks: false,
                clouds: false,
                providers: false,
                long: false,
                lineless: false,
                second: false,
                vpn: false,
                placed: false,
            },
        ),
        ("long networks", Has { long: true, placed: false, ..PLAIN }),
        (
            "long networks, much open",
            Has {
                long: true,
                lineless: false,
                second: false,
                placed: false,
                cables: true,
                unknown_watts: true,
                unknown_battery: true,
                status: true,
                ..PLAIN
            },
        ),
        (
            "long networks, all open, and clouds",
            Has {
                long: true,
                placed: false,
                cables: true,
                unknown_watts: true,
                unknown_battery: true,
                ratings: true,
                clouds: true,
                status: true,
                ..PLAIN
            },
        ),
        ("clouds", Has { clouds: true, ..PLAIN }),
        ("clouds, loose ends", Has { clouds: true, sites: true, placed: false, ..PLAIN }),
        (
            "everything, racks and clouds",
            Has {
                cables: true,
                transfer: true,
                sites: true,
                ratings: true,
                unknown_watts: true,
                unknown_battery: true,
                status: true,
                through: true,
                data: true,
                gaps: true,
                guesses: true,
                anywhere: true,
                racks: true,
                clouds: true,
                providers: false,
                long: false,
                lineless: false,
                second: false,
                vpn: false,
                placed: false,
            },
        ),
        ("no line drawn", Has { lineless: true, sites: true, placed: false, ..PLAIN }),
        (
            "no line drawn, much open",
            Has {
                lineless: true,
                second: false,
                placed: false,
                cables: true,
                unknown_watts: true,
                unknown_battery: true,
                ratings: true,
                status: true,
                racks: true,
                ..PLAIN
            },
        ),
        ("at a provider", Has { clouds: true, providers: true, ..PLAIN }),
        ("at a provider, loose ends", Has { providers: true, sites: true, placed: false, ..PLAIN }),
        (
            "at a provider, much open",
            Has {
                providers: true,
                clouds: true,
                placed: false,
                cables: true,
                unknown_watts: true,
                unknown_battery: true,
                ratings: true,
                status: true,
                through: true,
                data: true,
                anywhere: true,
                racks: true,
                ..PLAIN
            },
        ),
        ("long networks, at a provider", Has { long: true, providers: true, placed: false, ..PLAIN }),
    ]
}

/// Compares in every group of designs, those with everything at a provider by themselves.
fn in_every_group(providers: bool) {
    in_these(groups().into_iter().filter(|(_, has)| has.providers == providers));
}

fn in_these(kinds: impl IntoIterator<Item = (&'static str, Has)>) {
    let only = std::env::var("ONLY").ok();
    let mut bad = 0;
    for (name, has) in kinds {
        if only.as_deref().is_some_and(|o| o != name) {
            continue;
        }
        // Without the optimiser it takes many times as long.
        let usual = if cfg!(debug_assertions) { 60 } else { 400 };
        let (asked, answers, _, found) = compare(has, rounds(usual), seed());
        let wrong: usize = found.values().map(|f| f.0).sum();
        bad += wrong;
        println!("== {name}: {asked} questions, {answers} answers, {wrong} differ");
        for (what, (n, shown)) in found {
            println!("   {n} x {what}\n      {shown}");
        }
    }
    assert_eq!(bad, 0);
}

/// How much the ready-made designs leave open that an answer could hang on.
#[test]
#[ignore = "prints"]
fn what_is_left_open() {
    let mut all: Vec<(&str, Document)> = nexmap_running::sizes::ALL.iter().map(|(n, m)| (*n, m())).collect();
    all.push(("example office", nexmap_running::examples::office()));
    all.push(("example home", nexmap_running::examples::home()));
    all.push(("sample office", nexmap_running::samples::office()));
    all.push(("sample home", nexmap_running::samples::home()));
    for (name, d) in all {
        let is_ups = |x: &Device| x.device_type == DeviceType::Ups;
        let ups: Vec<&Device> = d.devices.iter().filter(|x| is_ups(x)).collect();
        let gear: Vec<&Device> = d
            .devices
            .iter()
            .filter(|x| {
                !is_ups(x) && x.device_type != DeviceType::Isp && x.device_type != DeviceType::PatchPanel
            })
            .collect();
        let joined = |x: &Device| {
            d.links.iter().any(|l| l.touches(&x.id))
                || d.rack_cables.iter().any(|c| c.a_end.device_id == x.id || c.b_end.device_id == x.id)
        };
        let design = Design::new(&d);
        let mains = Ask::new(&design, &[Key::Mains]).map(|a| a.sentence(&design));
        println!(
            "{name}: gear {}, without watts {}, without a cable {}; ups+strips {}, without a rating {}, without a battery size {}; services {}, without needs {}, without a place {}; both a link and a rack cable: {}; open {}, through {}, data on {}; planned {}; power cut: {:?}",
            gear.len(),
            gear.iter().filter(|x| x.watts.is_none()).count(),
            gear.iter().filter(|x| !joined(x)).count(),
            ups.len(),
            ups.iter().filter(|x| x.rated_watts.is_none() && x.rated_amps.is_none()).count(),
            ups.iter().filter(|x| x.battery_wh.is_none()).count(),
            d.services.len(),
            d.services.iter().filter(|s| s.needs.is_empty()).count(),
            d.services.iter().filter(|s| s.runs_on.is_empty()).count(),
            !d.links.is_empty() && !d.rack_cables.is_empty(),
            d.services.iter().filter(|s| s.reach == Some(Reach::Open)).count(),
            d.services.iter().filter(|s| s.through_id.is_some()).count(),
            d.services.iter().filter(|s| !s.data_on.is_empty()).count(),
            d.devices.iter().filter(|x| x.status == Some(Lifecycle::Planned)).count(),
            mains
        );
    }
}

/// Each decision once, by hand: what the calculation above has to say.
#[test]
fn the_calculation_follows_the_decisions() {
    use DeviceType::*;
    let dev = |kind: DeviceType| Dev {
        rack: None,
        strip: false,
        transfer: false,
        wh: None,
        watts: if matches!(kind, Ups | Isp) { Some(0.) } else { Some(100.) },
        rated: None,
        status: Status::Used,
        kind,
    };
    let need = |any: &[To]| Want { any: any.to_vec(), least: 1, optional: false };
    let on = |d: usize| Svc { hosts: vec![To::Dev(d)], ..Svc::default() };
    let link = |a, b| (a, b, false, How::Link);
    let mains = Broken { mains: true, ..Broken::default() };
    let gone = |d: usize| Broken { dev: vec![d], ..Broken::default() };

    // 1. Overload: 2 UPS, 4 hosts on both; one fails. A rating that nobody wrote is no answer.
    let mut p = Plan { devs: vec![dev(Ups), dev(Ups)], ..Plan::default() };
    for n in 2..6 {
        p.devs.push(Dev { watts: Some(400.), ..dev(Server) });
        p.plugs.extend([(n, Some(0)), (n, Some(1))]);
    }
    assert_eq!(truth(&p, &gone(0)).dev[2], End::GoesOn);
    p.devs[0].rated = Some(1000.);
    p.devs[1].rated = Some(1000.);
    assert_eq!(truth(&p, &gone(0)).dev[2], End::Stops(0.));
    p.devs[2].watts = None;
    p.devs[1].rated = Some(1300.);
    assert_eq!(truth(&p, &gone(0)).dev[2], End::NotKnown);
    // Something else that fails puts nothing more on it.
    assert_eq!(truth(&p, &gone(5)).dev[2], End::GoesOn);

    // 2. A power cut with an unknown load or battery stops it, at some time.
    let mut p = Plan {
        devs: vec![Dev { wh: Some(100.), ..dev(Ups) }, dev(Server)],
        plugs: vec![(1, Some(0))],
        ..Plan::default()
    };
    assert_eq!(truth(&p, &mains).dev[1], End::Stops(60.));
    p.devs[1].watts = None;
    assert_eq!(truth(&p, &mains).dev[1], End::Later);

    // 3. Without a cable: a printer does not matter, a switch may, and the last line surely does.
    let mut p = Plan {
        devs: vec![dev(Isp), dev(Switch), dev(EndUser), dev(Server)],
        links: vec![link(0, 1), link(1, 2)],
        ..Plan::default()
    };
    p.svcs.push(Svc { needs: vec![need(&[To::Net])], ..on(3) });
    assert_eq!(truth(&p, &gone(2)).svc[0], End::GoesOn);
    assert_eq!(truth(&p, &gone(1)).svc[0], End::NotKnown);
    assert_eq!(truth(&p, &gone(0)).svc[0], End::Stops(0.));
    p.who.push(Who { at: vec![], needs: vec![need(&[To::Net])] });
    assert_eq!(truth(&p, &gone(0)).who[0], End::Stops(0.));

    // People at no device: no switch makes them doubtful. What they use, and the last line, do.
    p.svcs[0].needs = vec![];
    p.who = vec![Who { at: vec![], needs: vec![need(&[To::Svc(0)])] }];
    assert_eq!(truth(&p, &gone(1)).who[0], End::GoesOn);
    assert_eq!(truth(&p, &gone(0)).who[0], End::GoesOn);
    assert_eq!(truth(&p, &gone(3)).who[0], End::Stops(0.));
    p.svcs[0].hosts = vec![To::Net];
    assert_eq!(truth(&p, &gone(0)).who[0], End::Stops(0.));
    // A NAS behind a switch that fails is up, and nobody in the house can reach it. With another
    // switch beside it, somebody may.
    let mut home = Plan {
        devs: vec![dev(Isp), dev(Router), dev(Switch), dev(Nas), dev(Switch)],
        links: vec![link(0, 1), link(1, 2), link(2, 3)],
        svcs: vec![on(3)],
        who: vec![Who { at: vec![], needs: vec![need(&[To::Svc(0)])] }],
        ..Plan::default()
    };
    let ends = truth(&home, &gone(2));
    assert_eq!((ends.svc[0], ends.who[0]), (End::GoesOn, End::Stops(0.)));
    assert_eq!(truth(&home, &gone(0)).who[0], End::GoesOn);
    home.links.push(link(3, 4));
    assert_eq!(truth(&home, &gone(2)).who[0], End::GoesOn);
    // Nor does a need that was only proposed.
    p.svcs[0] = Svc { guesses: vec![To::Dev(1)], ..on(3) };
    assert_eq!(truth(&p, &gone(1)).svc[0], End::GoesOn);

    // 4. A need of which nothing is left makes nothing uncertain.
    p.svcs[0].needs = vec![need(&[])];
    assert_eq!(truth(&p, &gone(1)).svc[0], End::GoesOn);

    // 5. What is in use does not count on what is planned; planned things count on both.
    let mut p = Plan {
        devs: vec![dev(Server), Dev { status: Status::Planned, ..dev(Server) }],
        links: vec![link(0, 1)],
        ..Plan::default()
    };
    p.svcs = vec![
        Svc { hosts: vec![To::Dev(0), To::Dev(1)], ..Svc::default() },
        Svc { needs: vec![need(&[To::Svc(0)])], status: Status::Planned, ..on(1) },
    ];
    let ends = truth(&p, &gone(0));
    assert_eq!((ends.svc[0], ends.svc[1]), (End::Stops(0.), End::GoesOn));
    p.devs[1].status = Status::Out;
    assert_eq!(truth(&p, &gone(0)).dev[1], End::Off);

    // 6. All that its data is on.
    let mut p = Plan {
        devs: vec![dev(Server), dev(Nas), dev(Nas)],
        links: vec![link(0, 1), link(1, 2)],
        ..Plan::default()
    };
    p.svcs = vec![Svc { data: vec![To::Dev(1), To::Dev(2)], ..on(0) }];
    assert_eq!(truth(&p, &gone(2)).svc[0], End::Stops(0.));

    // 7. A link whose two ends are cabled elsewhere is a question, one with a single cabled end is not.
    let mut p = Plan { devs: vec![dev(Server), dev(Switch), dev(Switch), dev(Nas)], ..Plan::default() };
    p.svcs = vec![Svc { needs: vec![need(&[To::Dev(3)])], ..on(0) }];
    p.links =
        vec![link(0, 1), (0, 2, false, How::Cable), (1, 3, false, How::Cable), (2, 3, false, How::Cable)];
    assert_eq!(truth(&p, &gone(2)).svc[0], End::NotKnown);
    assert_eq!(truth(&p, &gone(1)).svc[0], End::GoesOn);
    p.links[1].3 = How::Link;
    assert_eq!(truth(&p, &gone(2)).svc[0], End::GoesOn);

    // 8. A host that is up but cut off gives way to one that is not.
    let mut p = Plan {
        devs: vec![dev(Server), dev(Switch), dev(Server), dev(Nas)],
        links: vec![link(0, 1), link(1, 3), link(2, 3)],
        ..Plan::default()
    };
    p.svcs =
        vec![Svc { hosts: vec![To::Dev(0), To::Dev(2)], needs: vec![need(&[To::Dev(3)])], ..Svc::default() }];
    assert_eq!(truth(&p, &gone(1)).svc[0], End::GoesOn);

    // 9. Cut off: a switch behind a router, with the line drawn elsewhere or not at all. One that
    // was alone before is not newly cut off, nor is one that still has somebody.
    let mut p = Plan {
        devs: vec![dev(Isp), dev(Router), dev(Switch), dev(Server)],
        links: vec![link(1, 2)],
        ..Plan::default()
    };
    let cut = |p: &Plan, d: usize| truth(p, &gone(d)).cut;
    assert_eq!(cut(&p, 1), [End::GoesOn, End::GoesOn, End::Stops(0.), End::GoesOn]);
    p.links.push(link(2, 3));
    assert_eq!(cut(&p, 1), [End::GoesOn; 4]);
    // With the line behind the router, those left together are without it.
    p.links.push(link(0, 1));
    assert_eq!(cut(&p, 1)[2..], [End::Stops(0.), End::Stops(0.)]);
    // Somebody who says nothing of their needs notices, wherever they are cut off, now or later.
    let mut home = Plan {
        devs: vec![dev(Isp), Dev { wh: Some(100.), ..dev(Ups) }, dev(Switch), dev(Laptop), dev(Laptop)],
        links: vec![link(0, 2), link(2, 3)],
        plugs: vec![(2, Some(1))],
        who: vec![Who { at: vec![3], needs: vec![] }, Who { at: vec![3, 4], needs: vec![] }],
        ..Plan::default()
    };
    assert_eq!(truth(&home, &gone(2)).notice, [End::Stops(0.), End::GoesOn]);
    assert_eq!(truth(&home, &mains).notice, [End::Stops(60.), End::GoesOn]);
    assert_eq!(truth(&home, &gone(2)).who, [End::GoesOn; 2]);
    home.links.push(link(2, 4));
    assert_eq!(truth(&home, &gone(2)).notice, [End::Stops(0.); 2]);
    // An access point that a planned switch feeds is off before; the switch is not told as lost.
    let p = Plan {
        devs: vec![dev(Isp), dev(AccessPoint), Dev { status: Status::Planned, ..dev(Switch) }],
        links: vec![link(0, 1), (1, 2, true, How::Link)],
        ..Plan::default()
    };
    let ends = truth(&p, &gone(1));
    assert_eq!((ends.dev[1], ends.cut[2]), (End::Off, End::GoesOn));

    // 10. In a rack nobody has to draw cords: feed A is the strip on A, and that hangs on its UPS.
    let racked = |kind, strip, feed| Dev { strip, rack: Some(feed), ..dev(kind) };
    let p = Plan {
        devs: vec![
            racked(Ups, true, 0),
            racked(Ups, false, 0),
            racked(Server, false, 0),
            racked(Nas, false, 2),
        ],
        ..Plan::default()
    };
    let ends = truth(&p, &gone(1));
    assert_eq!(ends.dev[0], End::Stops(0.));
    assert_eq!((ends.dev[2], ends.dev[3]), (End::Stops(0.), End::Stops(0.)));
    assert_eq!(in_rack(&p, 3, 1), []);

    // Open through a proxy: it runs, and nobody can open it.
    let mut p = Plan { devs: vec![dev(Server), dev(Laptop)], links: vec![link(0, 1)], ..Plan::default() };
    p.svcs = vec![on(0), Svc { through: Some(0), ..on(0) }];
    p.who = vec![Who { at: vec![1], needs: vec![need(&[To::Svc(1)])] }];
    let ends = truth(&p, &Broken { svc: vec![0], ..Broken::default() });
    assert_eq!((ends.svc[1], ends.who[0]), (End::GoesOn, End::Stops(0.)));

    // A transfer switch, and somebody at two devices.
    let mut p = Plan {
        devs: vec![dev(Ups), dev(Ups), Dev { strip: true, transfer: true, ..dev(Ups) }, dev(Server)],
        ..Plan::default()
    };
    p.plugs = vec![(2, Some(0)), (2, Some(1)), (3, Some(2))];
    p.who = vec![Who { at: vec![0, 3], needs: vec![] }];
    let ends = truth(&p, &gone(0));
    assert_eq!((ends.dev[3], ends.who[0]), (End::GoesOn, End::GoesOn));
}

fn p_who(any: &[To]) -> Who {
    Who { at: vec![], needs: vec![Want { any: any.to_vec(), least: 1, optional: false }] }
}

/// "Cut off" or "without internet", clouds, and the parts a network falls into.
#[test]
fn the_calculation_knows_the_parts() {
    use DeviceType::*;
    let gone = |d: usize| Broken { dev: vec![d], ..Broken::default() };
    let mains = Broken { mains: true, ..Broken::default() };
    let plan = |kinds: &[DeviceType], links: &[(usize, usize)]| Plan {
        devs: kinds.iter().cloned().map(own).collect(),
        links: links.iter().map(|(a, b)| link(*a, *b)).collect(),
        ..Plan::default()
    };
    let split = |when: Moment, parts: &[&[usize]], online: bool| Split {
        when,
        parts: Some(parts.iter().map(|part| part.to_vec()).collect()),
        online: Some(online),
        why: vec![],
    };
    let told = |first: Vec<Split>, more: bool| Parts { first, more: Some(more), is_open: false };
    let now = |parts: &[&[usize]]| told(vec![split(Moment::AtOnce, parts, false)], false);
    let whole = || told(vec![], false);

    // A line, a router, a switch with three behind it, and one with two.
    let kinds = [Isp, Router, Switch, Server, Server, Server, Switch, Nas, Nas];
    let ways = [(0, 1), (1, 2), (2, 3), (2, 4), (2, 5), (2, 6), (6, 7), (6, 8)];
    let mut p = plan(&kinds, &ways);
    let ends = truth(&p, &gone(0));
    assert_eq!((ends.parts, ends.offline[8]), (whole(), Some(true)));
    // The three that are left together are less than half of the seven that still run.
    let ends = truth(&p, &gone(2));
    assert_eq!(ends.parts, whole());
    assert_eq!((ends.offline[1], ends.offline[3], ends.offline[7]), (None, Some(false), Some(false)));
    // One device is no part, and nor is a line with one device.
    p.links.push(link(3, 4));
    let ends = truth(&p, &gone(2));
    assert_eq!(
        (ends.parts, ends.offline[3], ends.offline[7]),
        (now(&[&[3, 4], &[6, 7, 8]]), Some(false), Some(false))
    );
    p.devs[5].status = Status::Out;
    assert_eq!(truth(&p, &gone(2)).offline[7], Some(true));
    // What is planned, out of use, or somebody else's makes no part and is not counted.
    p.devs[8].status = Status::Planned;
    assert_eq!(truth(&p, &gone(2)).parts, now(&[&[3, 4], &[6, 7]]));
    p.devs[7].kind = Cloud;
    assert_eq!(truth(&p, &gone(2)).parts, whole());
    // Nor is it a part of its own what hangs together over a cloud.
    p.devs[8].status = Status::Used;
    p.links.push(link(7, 4));
    assert_eq!(truth(&p, &gone(2)).parts, whole());

    // Two lots that were apart before are nothing new, and the one that stays whole is not told.
    let ways = [(0, 1), (1, 2), (2, 3), (3, 4), (5, 6)];
    let mut p = plan(&[Server, Server, Switch, Server, Server, Server, Server], &ways);
    assert_eq!(truth(&p, &gone(2)).parts, now(&[&[0, 1], &[3, 4]]));
    assert_eq!(truth(&p, &gone(6)).parts, whole());
    // A line that is lost with it does not hide the parts.
    p.devs[2].kind = Isp;
    assert_eq!(truth(&p, &gone(2)).parts, now(&[&[0, 1], &[3, 4]]));
    p.devs[2].kind = Switch;

    let unknown = Split { when: Moment::NotKnown, parts: None, online: None, why: vec![Open::Link] };
    // A way around that has no cable, where both of its ends have one: nobody knows.
    p.links = vec![link(0, 1), link(3, 4), (1, 2, false, How::Cable), (2, 3, false, How::Cable), link(1, 3)];
    assert_eq!(truth(&p, &gone(2)).parts, Parts { first: vec![unknown.clone()], more: None, is_open: false });
    p.links[4].3 = How::Cable;
    assert_eq!(truth(&p, &gone(2)).parts, whole());

    // The switch between two pairs of laptops hangs on a battery.
    let mut p = plan(&[Laptop, Laptop, Switch, Laptop, Laptop, Ups], &ways[..4]);
    p.plugs = vec![(2, Some(5))];
    p.devs[5].wh = Some(100.);
    assert_eq!(
        truth(&p, &mains).parts,
        told(vec![split(Moment::Later(Some(120.)), &[&[0, 1], &[3, 4]], false)], false)
    );
    p.devs[5].wh = None;
    assert_eq!(
        truth(&p, &mains).parts,
        told(vec![split(Moment::Later(None), &[&[0, 1], &[3, 4]], false)], false)
    );

    // A cloud goes on in a power cut and is never cut off. What lies behind it is out of reach.
    let mut p = plan(&[Isp, Router, Server, Cloud, Server], &[(0, 1), (1, 2), (0, 3), (3, 4)]);
    p.svcs = vec![Svc { hosts: vec![To::Dev(4)], ..Svc::default() }];
    p.svcs.push(Svc {
        hosts: vec![To::Dev(2)],
        needs: vec![Want { any: vec![To::Svc(0)], least: 1, optional: false }],
        ..Svc::default()
    });
    let ends = truth(&p, &gone(0));
    assert_eq!((ends.dev[3], ends.cut[3]), (End::GoesOn, End::GoesOn));
    assert_eq!((ends.svc[0], ends.svc[1]), (End::GoesOn, End::Stops(0.)));
    assert_eq!(truth(&p, &mains).dev[3], End::GoesOn);
    // The line fails, and Mail is drawn as a cloud beside the firewall. It runs, and nobody in the
    // office reaches it.
    let need = |any: &[To]| Want { any: any.to_vec(), least: 1, optional: false };
    let on = |d: usize| Svc { hosts: vec![To::Dev(d)], ..Svc::default() };
    let mut p = plan(&[Isp, Firewall, Switch, EndUser, Cloud], &[(0, 1), (1, 2), (2, 3), (1, 4)]);
    p.svcs = vec![Svc { needs: vec![need(&[To::Net])], ..on(4) }];
    p.who = vec![
        Who { at: vec![3], needs: vec![need(&[To::Svc(0)])] },
        Who { at: vec![], ..p_who(&[To::Svc(0)]) },
    ];
    let ends = truth(&p, &gone(0));
    assert_eq!((ends.svc[0], ends.offline[3]), (End::GoesOn, Some(true)));
    assert_eq!(ends.who, [End::Stops(0.); 2]);
    // With a second line it is reached, and with none drawn at all the drawing counts.
    p.devs.push(own(Isp));
    p.links.push(link(5, 2));
    assert_eq!(truth(&p, &gone(0)).who, [End::GoesOn; 2]);
    p.links.retain(|l| l.0 != 0 && l.0 != 5);
    assert_eq!(truth(&p, &gone(0)).who[0], End::GoesOn);

    // A cloud between two sites, with the line at the main router: the branch stays joined, and is
    // without internet as the office is. What runs on the server there goes on for the office.
    let kinds = [Isp, Router, EndUser, Cloud, Router, Server, EndUser];
    let mut p = plan(&kinds, &[(0, 1), (1, 2), (1, 3), (3, 4), (4, 5), (4, 6)]);
    p.svcs = vec![on(5), Svc { needs: vec![need(&[To::Svc(0)])], ..on(2) }];
    p.who = vec![p_who(&[To::Svc(0)]), p_who(&[To::Svc(1)]), p_who(&[To::Net])];
    (p.who[0].at, p.who[1].at, p.who[2].at) = (vec![2], vec![6], vec![6]);
    let ends = truth(&p, &gone(0));
    assert_eq!((ends.svc, ends.parts), (vec![End::GoesOn; 2], whole()));
    assert_eq!(ends.who, [End::GoesOn, End::GoesOn, End::Stops(0.)]);
    assert_eq!([1, 2, 4, 5, 6].map(|d| ends.offline[d]), [Some(true); 5]);
    // What the drawing cannot tell apart from this: a rented server behind a cloud beside the
    // firewall looks like a branch and stays reachable, and what runs on the cloud between the
    // sites looks like Mail and is out of reach.
    let mut rented = plan(&[Isp, Firewall, EndUser, Cloud, Server], &[(0, 1), (1, 2), (1, 3), (3, 4)]);
    rented.svcs = vec![on(4)];
    rented.who = vec![Who { at: vec![2], ..p_who(&[To::Svc(0)]) }];
    assert_eq!(truth(&rented, &gone(0)).who, [End::GoesOn]);
    let mut shared = p.clone();
    shared.svcs[0] = on(3);
    assert_eq!(truth(&shared, &gone(0)).who[0], End::Stops(0.));
    // The cloud itself fails: two parts.
    let ends = truth(&p, &gone(3));
    assert_eq!((ends.parts, ends.who[0]), (now(&[&[1, 2], &[4, 5, 6]]), End::Stops(0.)));
    // The line at the cloud instead: the branch still has the internet.
    p.links[0] = link(0, 3);
    assert_eq!(truth(&p, &gone(0)).who, [End::GoesOn; 3]);

    // Everything at a provider: a machine behind it still has the internet when our line fails, and
    // none of it is named, nor counted.
    for kind in AT_A_PROVIDER {
        let mut p = plan(&[Isp, Router, Server, kind.clone(), Vm], &[(0, 1), (1, 2), (0, 3), (3, 4)]);
        let own_line = p.devs.len();
        p.devs.push(own(Isp));
        p.links = vec![link(own_line, 1), link(1, 2), link(0, 3), link(3, 4), link(0, own_line)];
        let ends = truth(&p, &gone(own_line));
        let cut = [1, 2, 3, 4].map(|d| ends.offline[d]);
        assert_eq!(cut, [Some(true), Some(true), None, None], "{kind}");
        // Beside our firewall it is none, and takes no part.
        p.links[2] = link(1, 3);
        let ends = truth(&p, &gone(own_line));
        assert_eq!([1, 2, 3, 4].map(|d| ends.offline[d]), [Some(true), Some(true), None, Some(true)]);
        assert_eq!(truth(&p, &gone(3)).offline, [None, None, None, None, Some(false), None]);
    }

    // Where no line is drawn, the cloud is the line.
    let p = plan(&[Cloud, Router, Server], &[(0, 1), (1, 2)]);
    let ends = truth(&p, &Broken { net: true, ..Broken::default() });
    assert_eq!((ends.offline[1], ends.offline[2]), (Some(true), Some(true)));

    // Needs that are all optional or missing say nothing.
    let mut p = plan(&[Isp, Switch, Laptop], &[(0, 1), (1, 2)]);
    let want = |any: &[To], optional| Want { any: any.to_vec(), least: 1, optional };
    p.who = vec![
        Who { at: vec![2], needs: vec![want(&[To::Net], true), want(&[], false)] },
        Who { at: vec![2], needs: vec![want(&[To::Net], true), want(&[To::Dev(2)], false)] },
    ];
    assert_eq!(truth(&p, &gone(1)).notice, [End::Stops(0.), End::GoesOn]);

    // Two parts with a line each, and with a line for one of them.
    let ways = [(0, 1), (1, 2), (2, 3), (3, 4), (5, 0), (6, 4)];
    let mut p = plan(&[Server, Server, Switch, Server, Server, Isp, Isp], &ways);
    let parts: &[&[usize]] = &[&[0, 1], &[3, 4]];
    assert_eq!(truth(&p, &gone(2)).parts, told(vec![split(Moment::AtOnce, parts, true)], false));
    let both = Broken { dev: vec![2, 5], ..Broken::default() };
    assert_eq!(truth(&p, &both).parts, told(vec![split(Moment::AtOnce, parts, false)], false));
    // One of them falls apart again when its battery is empty.
    p.devs.truncate(5);
    p.devs.extend([own(Laptop), own(Switch), own(Laptop), own(Laptop), own(Ups)]);
    p.devs[9].wh = Some(100.);
    p.devs[3].kind = Laptop;
    p.devs[4].kind = Laptop;
    p.links = [(0, 1), (1, 2), (2, 3), (3, 4), (4, 6), (6, 7), (7, 8)].map(|(a, b)| link(a, b)).into();
    p.plugs = vec![(6, Some(9))];
    p.devs[0].kind = Laptop;
    p.devs[1].kind = Laptop;
    let first = split(Moment::AtOnce, &[&[0, 1], &[3, 4, 6, 7, 8]], false);
    assert_eq!(truth(&p, &mains).parts, told(vec![first.clone()], true));
    assert_eq!(truth(&p, &gone(2)).parts, told(vec![first], false));
    // Two networks fall apart at the same moment, and are told apart.
    let kinds = [Laptop, Laptop, Switch, Laptop, Laptop, Laptop, Laptop, Switch, Laptop, Laptop];
    let ways = [(0, 1), (1, 2), (2, 3), (3, 4), (5, 6), (6, 7), (7, 8), (8, 9)];
    let two = plan(&kinds, &ways);
    let own_split = |parts: &[&[usize]]| split(Moment::AtOnce, parts, false);
    let both = vec![own_split(&[&[0, 1], &[3, 4]]), own_split(&[&[5, 6], &[8, 9]])];
    assert_eq!(truth(&two, &mains).parts, told(both.clone(), false));
    let turned = told(both.into_iter().rev().collect(), false);
    assert!(is_fine_parts(&turned, &truth(&two, &mains).parts));
    // It falls apart either way, and an uncabled link decides who is with whom.
    let mut p = plan(&[Server, Server, Switch, Server, Server, Server], &[(0, 1), (3, 4)]);
    p.links.extend([
        (1, 2, false, How::Cable),
        (2, 3, false, How::Cable),
        (5, 2, false, How::Cable),
        link(5, 1),
    ]);
    let open = Split { when: Moment::AtOnce, parts: None, online: Some(false), why: vec![Open::Link] };
    assert_eq!(truth(&p, &gone(2)).parts, told(vec![open], false));

    // Two switches on a battery each. Which is empty first decides who is with whom, and that hangs
    // on what one of them holds, or on what hangs on it.
    let kinds = [Laptop, Laptop, Switch, Laptop, Laptop, Switch, Laptop, Laptop, Ups, Ups];
    let mut p = plan(&kinds, &[0, 1, 2, 3, 4, 5, 6].map(|a| (a, a + 1)));
    p.plugs = vec![(2, Some(8)), (5, Some(9))];
    (p.devs[8].wh, p.devs[9].wh) = (Some(100.), None);
    let why = |p: &Plan| {
        let first = truth(p, &mains).parts.first;
        first.iter().map(|s| (s.parts.is_none(), s.why.clone())).collect::<Vec<_>>()
    };
    assert_eq!(why(&p), [(true, vec![Open::Battery])]);
    (p.devs[9].wh, p.devs[5].watts) = (Some(100.), None);
    assert_eq!(why(&p), [(true, vec![Open::Load])]);
    p.devs[9].wh = None;
    assert_eq!(why(&p), [(true, vec![Open::Load, Open::Battery])]);
    // Either may be named then, and with only one of them that one.
    let mut said = truth(&p, &mains).parts;
    said.first[0].why = vec![Open::Load];
    assert!(is_fine_parts(&said, &truth(&p, &mains).parts));
    (p.devs[9].wh, p.devs[5].watts) = (None, Some(50.));
    assert!(!is_fine_parts(&said, &truth(&p, &mains).parts));
    said.first[0].why = vec![Open::Battery];
    assert!(is_fine_parts(&said, &truth(&p, &mains).parts));
    said.first[0].why.clear();
    assert!(!is_fine_parts(&said, &truth(&p, &mains).parts));

    // An answer that leaves something out, says too much, or is not sure is found.
    let right = now(&[&[0, 1], &[3, 4]]);
    let not_sure = Parts { first: vec![unknown], more: None, is_open: false };
    let is_wrong = |said: &Parts| !is_fine_parts(said, &right);
    assert!(is_wrong(&whole()) && is_wrong(&not_sure) && !is_wrong(&right));
    assert!(is_wrong(&now(&[&[0, 1], &[3, 4, 5]])) && is_wrong(&Parts { more: Some(true), ..right.clone() }));

    // Our own line fails: a branch behind a cloud still has the internet, and is a part. An office
    // with a cloud beside its firewall has lost it.
    let kinds = [Isp, Router, Server, Cloud, Router, Server, Cloud];
    let p = plan(&kinds, &[(0, 1), (1, 2), (0, 3), (3, 4), (4, 5), (1, 6)]);
    let ends = truth(&p, &gone(0));
    assert_eq!((ends.offline[1], ends.offline[2]), (Some(true), Some(true)));
    assert_eq!((ends.cut[4], ends.cut[5]), (End::GoesOn, End::GoesOn));
    assert_eq!(ends.parts, now(&[&[1, 2], &[4, 5]]));
    // With the internet itself gone, the branch is without it as well.
    let ends = truth(&p, &Broken { net: true, ..Broken::default() });
    assert_eq!((ends.offline[2], ends.offline[5]), (Some(true), Some(true)));
}

fn own(kind: DeviceType) -> Dev {
    Dev {
        kind: kind.clone(),
        strip: false,
        transfer: false,
        wh: None,
        watts: if matches!(kind, DeviceType::Ups | DeviceType::Isp) { Some(0.) } else { Some(50.) },
        rated: None,
        rack: None,
        status: Status::Used,
    }
}

fn link(a: usize, b: usize) -> (usize, usize, bool, How) {
    (a, b, false, How::Link)
}

/// One design with one question, checked against the calculation and told with the app's words.
fn agrees(name: &str, p: &Plan, b: &Broken) {
    let document = document(p);
    let p = &as_built(p);
    if let Ok(dir) = std::env::var("KEEP") {
        let text = serde_json::to_string(&document).unwrap_or_default();
        std::fs::write(format!("{dir}/{name}.json"), text).unwrap_or_else(|e| panic!("{e}"));
    }
    let design = Design::new(&document);
    let said = Ask::new(&design, &keys(b)).map(|a| a.sentence(&design));
    println!("{name}: {said:?}");
    let found = differ(p, b);
    assert!(found.is_empty(), "{name}: {said:?} {found:?}");
}

/// A laptop has a battery, the switch before it stops when the UPS is empty: whoever sits there
/// notices then.
#[test]
fn quiet_people_notice_what_is_cut_off_later() {
    use DeviceType::*;
    let p = Plan {
        devs: vec![Dev { wh: Some(40.), ..own(Ups) }, own(Switch), own(Laptop)],
        links: vec![link(1, 2)],
        plugs: vec![(1, Some(0))],
        who: vec![Who { at: vec![2], needs: vec![] }],
        ..Plan::default()
    };
    agrees("later", &p, &Broken { mains: true, ..Broken::default() });
}

/// The second desk is only planned, so the first is the only one they have.
#[test]
fn a_planned_seat_is_no_seat() {
    use DeviceType::*;
    let p = Plan {
        devs: vec![own(Isp), own(Switch), own(EndUser), Dev { status: Status::Planned, ..own(EndUser) }],
        links: vec![link(0, 1), link(1, 2), link(1, 3)],
        who: vec![Who { at: vec![2, 3], needs: vec![] }],
        ..Plan::default()
    };
    agrees("planned", &p, &Broken { dev: vec![1], ..Broken::default() });
}

/// Two switches with a rack cable each to the first, and between them a link that has no cable.
fn half_cabled() -> Plan {
    use DeviceType::*;
    Plan {
        devs: vec![own(Isp), own(Switch), own(Switch), own(Server)],
        links: vec![
            link(0, 1),
            (1, 3, false, How::Both),
            (1, 2, false, How::Both),
            link(2, 3),
            (0, 2, false, How::Both),
        ],
        ..Plan::default()
    }
}

#[test]
fn a_link_without_a_cable_leaves_cut_off_open() {
    agrees("cable", &half_cabled(), &Broken { dev: vec![1], ..Broken::default() });
}

/// The comparison itself: "not known" is asked for where it is so, and nowhere else.
#[test]
fn cut_off_or_not_is_held_against_both_ways() {
    let (p, b) = (half_cabled(), Broken { dev: vec![1], ..Broken::default() });
    let own = truth(&p, &b);
    assert_eq!((own.dev[3], own.cut[2], own.cut[3]), (End::GoesOn, End::GoesOn, End::NotKnown));
    let what = |said: &Ends| against(&p, &b, said, &own).into_iter().map(|d| d.0).collect::<Vec<_>>();
    // The right answer, one that is too sure, and one that is never sure.
    let mut said = truth(&p, &b);
    assert_eq!(what(&said), [""; 0]);
    said.cut[3] = End::GoesOn;
    assert_eq!(what(&said), ["open d3"]);
    said.cut[3] = End::Stops(0.);
    assert_eq!(what(&said), ["open d3"]);
    said.cut = vec![End::NotKnown; 4];
    assert_eq!(what(&said), ["unsure d0", "unsure d2"]);
    // Where it is cut off for certain, "not known" is no answer either.
    let mut p = p;
    p.links.retain(|l| (l.0, l.1) != (2, 3));
    let own = truth(&p, &b);
    assert_eq!(own.cut[3], End::Stops(0.));
    let mut said = truth(&p, &b);
    said.cut[3] = End::NotKnown;
    let found = against(&p, &b, &said, &own);
    assert!(found.iter().any(|d| d.0 == "unsure d3"), "{found:?}");
}

/// Our own line fails. Somebody else's service on the internet is as reachable as before.
#[test]
fn a_cloud_is_not_cut_off_by_our_line() {
    for (name, d, line) in [
        ("office", nexmap_running::examples::office(), "Fibre line"),
        ("home", nexmap_running::examples::home(), "Fibre line"),
    ] {
        let design = Design::new(&d);
        let at = design.things.iter().find(|t| *t.name == *line).map(|t| t.key.clone());
        let ask = at.and_then(|k| Ask::new(&design, &[k])).unwrap_or_else(|| panic!("no {line}"));
        let is_cloud = |i: &&usize| match &design.things[**i].key {
            Key::Device(id) => d.devices.iter().any(|x| x.id == *id && x.device_type == DeviceType::Cloud),
            _ => false,
        };
        let clouds: Vec<_> = ask.cut.iter().filter(is_cloud).map(|i| &design.things[*i].name).collect();
        assert!(clouds.is_empty(), "{name}: {} names {clouds:?}", ask.sentence(&design));
    }
}

/// The internet is no device, so a service out there takes none with it.
#[test]
fn the_internet_is_no_device_that_stops() {
    let p = Plan {
        devs: vec![own(DeviceType::Nas)],
        svcs: vec![Svc { hosts: vec![To::Net], ..Svc::default() }],
        ..Plan::default()
    };
    let design = Design::new(&document(&p));
    let ask = Ask::new(&design, &keys(&Broken { svc: vec![0], ..Broken::default() })).unwrap();
    assert_eq!(ask.sentence(&design), "Nothing else stops.");
}

/// Two devices that are joined to nothing: when one fails, the other has lost nothing.
#[test]
fn a_device_without_a_link_loses_no_network() {
    let p = Plan { devs: vec![own(DeviceType::Nas), own(DeviceType::Switch)], ..Plan::default() };
    let design = Design::new(&document(&p));
    let ask = Ask::new(&design, &keys(&Broken { dev: vec![0], ..Broken::default() })).unwrap();
    assert_eq!(ask.sentence(&design), "Nothing else stops.");
}

/// A battery that lasts nobody knows how long, and two links without a cable: with them drawn or
/// not decides whether there are parts, whenever the battery is empty.
#[test]
fn a_battery_is_not_blamed_for_a_missing_cable() {
    use DeviceType::*;
    let cable = |a, b| (a, b, false, How::Cable);
    let p = Plan {
        devs: [Laptop, Laptop, Switch, Laptop, Laptop, Ups].map(own).to_vec(),
        links: vec![link(0, 1), cable(0, 2), link(2, 3), cable(3, 4)],
        plugs: vec![(2, Some(5))],
        ..Plan::default()
    };
    let design = Design::new(&document(&p));
    let ask = Ask::new(&design, &keys(&Broken { mains: true, ..Broken::default() })).unwrap();
    let said = ask.sentence(&design);
    assert!(said.contains("a link has no cable") && !said.contains("battery"), "{said}");
}
