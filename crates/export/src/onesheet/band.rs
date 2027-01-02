//! What passes the network on, as it is: a row of its ports, and under each what is plugged
//! into it. Cables go straight down and nothing crosses. Where one cannot, words say so at
//! both ends.

use nexmap_running::plan::Is;

use super::{
    lay::{Lay, NEEDS},
    marks::{BIG, BODY, Block, CODE, DIM, NAME, QUIET, SMALL, Shape, Tone, What, broken, pt, rect},
    read::{Gear, megabits},
};
use crate::{document::natural, names};

/// What is on a stretch of ports.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// Where the network comes from: the line, or what this hangs on.
    Up,
    Free,
    /// A cable is in it, and nobody has written down where that leads behind this panel or socket.
    Open(String),
    /// One piece of gear.
    One(usize),
    /// The same, which passes the network on and is drawn by itself.
    Child(usize),
    /// Several, counted.
    Many(Vec<usize>),
    /// One with so much in it that it stands below, in a frame of its own.
    Big(usize),
    /// Joined to something that is drawn elsewhere.
    Other(usize),
}

#[derive(Clone, Debug)]
pub struct Seg {
    pub kind: Kind,
    /// Ports by their number on the device. Empty where nobody has written one down.
    pub ports: Vec<usize>,
    pub wires: Vec<usize>,
    /// Everything in it is named, which takes room.
    wide: bool,
    x: f64,
    w: f64,
}

impl Seg {
    fn new(kind: Kind, ports: Vec<usize>, wires: Vec<usize>) -> Self {
        Self { kind, ports, wires, wide: false, x: 0., w: 0. }
    }

    fn mid(&self) -> f64 {
        self.x + self.w / 2.
    }

    /// The least it needs, and the most that does it any good.
    fn wants(&self) -> (f64, f64) {
        let ports = self.ports.len().max(1) as f64;
        match &self.kind {
            Kind::Up => (ports * 46. + 8., ports * 62.),
            Kind::Free | Kind::Open(_) if self.ports.len() > 2 => {
                ((ports * 12. + 10.).clamp(46., 66.), ports * 16. + 16.)
            }
            Kind::Free | Kind::Open(_) => (ports * 40. + 6., ports * 56.),
            Kind::One(_) => (102., 190.),
            Kind::Child(_) => (122., 220.),
            Kind::Many(all) => {
                let most = if self.wide { 1160. } else { 440. };
                ((ports.max(all.len() as f64 * 0.4) * 13. + 8.).clamp(140., 420.), most)
            }
            Kind::Big(_) => (ports * 46. + 8., ports * 62. + 58.),
            Kind::Other(_) => (74., 130.),
        }
    }
}

/// How much alike things are drawn together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Dense {
    /// Each by itself.
    Each,
    /// Four and more that are the same in every way.
    Alike,
    /// All of a kind that stand beside each other.
    Kind,
    /// Whatever stands beside each other.
    Counted,
}

const FACE: f64 = 84.;
const LANE: f64 = 26.;

/// How wide a cable of this speed is drawn. Nothing is said of one nobody wrote down.
pub fn width_of(speed: Option<&str>) -> f64 {
    match speed.map(megabits) {
        None => 3.,
        Some(m) if m < 1000. => 2.,
        Some(m) if m < 2500. => 4.,
        Some(m) if m < 10_000. => 7.,
        Some(m) if m < 25_000. => 12.,
        Some(_) => 16.,
    }
}

impl Lay<'_> {
    /// The stretches of ports of a host, from the first port to the last, and then what is
    /// joined to it at no port that anybody has written down.
    pub fn segs(&self, host: usize, dense: Dense) -> Vec<Seg> {
        let f = self.f;
        let own = &f.gear[host];
        let outside = |g: usize| f.ways.iter().any(|w| w.chain.contains(&g));
        let up = own.up.as_ref().map(|(up, _)| *up);
        let kind = |far: usize| {
            let g = &f.gear[far];
            if Some(far) == up || outside(far) {
                Kind::Up
            } else if g.up.as_ref().is_none_or(|(at, _)| *at != host) {
                Kind::Other(far)
            } else if self.is_band(far) {
                Kind::Child(far)
            } else if g.is_big() && !self.brief {
                Kind::Big(far)
            } else {
                Kind::One(far)
            }
        };
        // By port, and by what is there.
        let mut at: Vec<Option<usize>> = vec![None; own.ports.len()];
        let mut bare: Vec<usize> = Vec::new();
        for wire in &own.wires {
            match f.wires[*wire].near(host).filter(|p| at[*p].is_none()) {
                Some(port) => at[port] = Some(*wire),
                None => bare.push(*wire),
            }
        }
        let mut out: Vec<Seg> = Vec::new();
        let same = |a: &Kind, b: &Kind| a == b && !matches!(a, Kind::Many(_));
        for (port, wire) in at.iter().enumerate() {
            let (kind, wires) = match wire {
                Some(wire) => (kind(f.wires[*wire].far(host).0), vec![*wire]),
                None => match &own.ports[port].open {
                    Some(end) => (Kind::Open(end.clone()), Vec::new()),
                    None => (Kind::Free, Vec::new()),
                },
            };
            match out.last_mut() {
                Some(last) if same(&last.kind, &kind) => {
                    last.ports.push(port);
                    last.wires.extend(wires);
                }
                _ => out.push(Seg::new(kind, vec![port], wires)),
            }
        }
        let mut rest: Vec<Seg> = Vec::new();
        for wire in bare {
            let kind = kind(f.wires[wire].far(host).0);
            match rest.iter_mut().chain(out.iter_mut()).find(|s| same(&s.kind, &kind)) {
                Some(seg) => seg.wires.push(wire),
                None => rest.push(Seg::new(kind, Vec::new(), vec![wire])),
            }
        }
        // Without ports they are in whatever order reads best.
        let rank = |s: &Seg| match &s.kind {
            Kind::Up => (0, String::new(), String::new()),
            Kind::Child(g) => (1, String::new(), f.gear[*g].name.clone()),
            Kind::One(g) if !f.gear[*g].wires.iter().all(|w| f.wires[*w].air) => {
                (2, f.gear[*g].kind.as_str().to_owned(), f.gear[*g].name.clone())
            }
            Kind::One(g) => (3, f.gear[*g].kind.as_str().to_owned(), f.gear[*g].name.clone()),
            Kind::Big(g) => (4, String::new(), f.gear[*g].name.clone()),
            _ => (5, String::new(), String::new()),
        };
        rest.sort_by(|a, b| {
            let (a, b) = (rank(a), rank(b));
            a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)).then_with(|| natural(&a.2, &b.2))
        });
        out.extend(rest);
        // One thing in two places is told once, and in words after that.
        let mut told: Vec<usize> = Vec::new();
        for seg in &mut out {
            if let Kind::One(g) | Kind::Child(g) | Kind::Big(g) = seg.kind {
                if told.contains(&g) { seg.kind = Kind::Other(g) } else { told.push(g) }
            }
        }
        if dense > Dense::Each { self.together(out, dense) } else { out }
    }

    /// Counts neighbours together.
    fn together(&self, segs: Vec<Seg>, dense: Dense) -> Vec<Seg> {
        let f = self.f;
        let key = |g: usize| {
            let own = &f.gear[g];
            (own.kind.as_str().to_owned(), own.role.clone(), own.nets.clone(), self.is_band(g))
        };
        let alike = |a: usize, b: usize| match dense {
            Dense::Counted => true,
            Dense::Kind => f.gear[a].kind == f.gear[b].kind,
            _ => key(a) == key(b),
        };
        let counts =
            |g: usize| dense == Dense::Counted || (f.gear[g].services == 0 && f.gear[g].down.is_empty());
        let mut out: Vec<Seg> = Vec::new();
        let mut i = 0;
        while i < segs.len() {
            let of = |s: &Seg| match s.kind {
                Kind::One(g) if counts(g) => Some((g, false)),
                Kind::Child(g) if dense == Dense::Counted => Some((g, true)),
                _ => None,
            };
            let Some((first, net)) = of(&segs[i]) else {
                out.push(segs[i].clone());
                i += 1;
                continue;
            };
            let mut j = i + 1;
            let mut all = vec![first];
            let mut last = i + 1;
            while let Some(seg) = segs.get(j) {
                match of(seg) {
                    Some((g, n)) if n == net && alike(first, g) => {
                        all.push(g);
                        last = j + 1;
                    }
                    // A few free ports between them do not part them.
                    None if seg.kind == Kind::Free && seg.ports.len() <= 6 => {}
                    _ => break,
                }
                j += 1;
            }
            let least = if dense >= Dense::Kind { 2 } else { 4 };
            if all.len() < least {
                out.push(segs[i].clone());
                i += 1;
                continue;
            }
            let run = &segs[i..last];
            let ports = run.iter().flat_map(|s| s.ports.clone()).collect();
            let wires = run.iter().flat_map(|s| s.wires.clone()).collect();
            let wide = self.roomy && all.len() > 7;
            out.push(Seg { wide, ..Seg::new(Kind::Many(all), ports, wires) });
            i = last;
        }
        out
    }

    /// Rows of stretches that fit in a width.
    fn rows(segs: Vec<Seg>, w: f64) -> Vec<Vec<Seg>> {
        let mut out: Vec<Vec<Seg>> = vec![Vec::new()];
        let mut used = 0.;
        for seg in segs {
            let need = seg.wants().0;
            if used + need > w && used > 0. {
                out.push(Vec::new());
                used = 0.;
            }
            used += need;
            if let Some(last) = out.last_mut() {
                last.push(seg);
            }
        }
        out
    }

    /// The least alike things are put together for everything on a host to stand side by side.
    pub fn density(&self, host: usize, w: f64, from: Dense) -> Dense {
        for dense in [Dense::Each, Dense::Alike, Dense::Kind, Dense::Counted] {
            if dense < from {
                continue;
            }
            let need: f64 = self.segs(host, dense).iter().map(|s| s.wants().0).sum();
            // Over a few rows, where a page has room for them.
            let rows = if self.spread && !self.brief { 4. } else { 1. };
            if need <= w * rows {
                return dense;
            }
        }
        Dense::Counted
    }

    /// The least room a host takes with as much on it as it has in this width, and how many
    /// frames are under it.
    pub fn need(&self, host: usize, w: f64, from: Dense) -> (f64, usize) {
        let segs = self.segs(host, self.density(host, w - 16., from));
        let bigs = segs.iter().filter(|s| matches!(s.kind, Kind::Big(_))).count();
        (segs.iter().map(|s| s.wants().0).sum(), bigs)
    }

    /// Gives the stretches their places. Where the things below them stand is known, so that
    /// each cable can go straight down into its own.
    fn space(segs: &mut [Seg], w: f64, below: &[(usize, f64, f64)]) {
        let need: f64 = segs.iter().map(|s| s.wants().0).sum();
        let more: f64 = segs.iter().map(|s| s.wants().1 - s.wants().0).sum();
        let spare = (w - need).max(0.);
        let share = if more > 0. { (spare / more).min(1.) } else { 0. };
        let range = |s: &Seg| match s.kind {
            Kind::Big(g) => below.iter().find(|b| b.0 == g).map(|b| (b.1, b.2)),
            _ => None,
        };
        // First with all the room each likes, then with less, until all the cables are straight.
        for share in [share, share * 0.6, share * 0.25, 0.] {
            for seg in segs.iter_mut() {
                let (least, most) = seg.wants();
                seg.w = least + (most - least) * share;
            }
            let mut left = w - segs.iter().map(|s| s.w).sum::<f64>();
            let mut x = 0.;
            let mut straight = true;
            for seg in segs.iter_mut() {
                if let Some((from, to)) = range(seg) {
                    let wait = (from + 16. - (x + seg.w / 2.)).max(0.);
                    let step = wait.min(left);
                    x += step;
                    left -= step;
                    let mid = x + seg.w / 2.;
                    straight &= mid >= from + 10. && mid <= to - 10.;
                }
                seg.x = x;
                x += seg.w;
            }
            if straight {
                break;
            }
        }
    }

    /// The colours of a cable, side by side, as wide as it is fast.
    pub fn cable(&self, b: &mut Block, x: f64, from: f64, to: f64, wire: usize, most: f64) {
        let own = &self.f.wires[wire];
        let wide = width_of(own.speed.as_deref()).min(most);
        let owner = None;
        if own.air {
            b.line(pt(x, from), pt(x, to), 1.6, self.tone(&own.nets), true, owner);
            return;
        }
        let nets: &[usize] = &own.nets;
        if nets.len() < 2 {
            b.fill(rect(x - wide / 2., from, wide, to - from), 0., self.tone(nets), owner);
            return;
        }
        let shown = &nets[..nets.len().min(8)];
        let each = (wide / shown.len() as f64).max(1.4);
        let left = x - each * shown.len() as f64 / 2.;
        for (n, net) in shown.iter().enumerate() {
            b.fill(rect(left + n as f64 * each, from, each, to - from), 0., Tone::Net(*net), owner);
        }
    }

    pub fn tone(&self, nets: &[usize]) -> Tone {
        match nets {
            [one] => Tone::Net(*one),
            _ => Tone::Cable,
        }
    }

    /// A socket, with the colour of what is in it.
    fn socket(
        &self,
        b: &mut Block,
        mid: f64,
        top: f64,
        port: Option<(usize, usize)>,
        wire: Option<usize>,
        small: bool,
    ) {
        let nets = self.nets_at(port, wire);
        let used = wire.is_some();
        let edge = match nets.as_slice() {
            [one] => Tone::Net(*one),
            [] if !used => Tone::Edge,
            [] => Tone::Cable,
            _ => Tone::Ink,
        };
        let cage = port.is_some_and(|(g, p)| self.f.gear[g].ports[p].cage);
        let frame = |r, line| Shape::Rect {
            rect: r,
            radius: if small { 2. } else { 4. },
            fill: Some(Tone::Wash),
            edge: Some((edge, line)),
            dashed: false,
        };
        let inside = if used { Tone::Ink } else { Tone::Edge };
        if small {
            b.mark(frame(rect(mid - 5., top + 7., 10., 10.), 1.4), None);
            b.fill(rect(mid - 2.2, top + 10., 4.4, 4.4), 0.6, inside, None);
            return;
        }
        let half = if cage { 21. } else { 16. };
        b.mark(frame(rect(mid - half, top, half * 2., 24.), 1.8), None);
        if cage {
            b.fill(rect(mid - half + 6., top + 7.5, half * 2. - 12., 9.), 1., inside, None);
        } else {
            b.fill(rect(mid - 8.5, top + 8., 17., 10.), 1., inside, None);
            b.fill(rect(mid - 4.5, top + 5., 9., 4.), 0.6, inside, None);
        }
        let shown = nets.len().min(6);
        for (n, net) in nets.iter().take(shown).enumerate() {
            let x = mid - (shown as f64 * 7. - 2.) / 2. + n as f64 * 7.;
            b.fill(rect(x, top + 28., 5., 5.), 1., Tone::Net(*net), None);
        }
    }

    /// The networks at a port: those of the cable in it, or of the port.
    fn nets_at(&self, port: Option<(usize, usize)>, wire: Option<usize>) -> Vec<usize> {
        let cable = wire.map(|w| self.f.wires[w].nets.clone()).unwrap_or_default();
        if !cable.is_empty() {
            return cable;
        }
        port.map(|(g, p)| self.f.gear[g].ports[p].nets.clone()).unwrap_or_default()
    }

    /// Where something hangs, in words: "CORE-1, port 3".
    pub fn hangs(&self, gear: usize) -> String {
        let Some((up, wires)) = &self.f.gear[gear].up else { return String::new() };
        let own = &self.f.gear[*up];
        let ports: Vec<&str> = wires
            .iter()
            .filter_map(|w| self.f.wires[*w].near(*up))
            .map(|p| own.ports[p].name.as_str())
            .filter(|n| !n.is_empty())
            .collect();
        match ports.as_slice() {
            [] => own.name.clone(),
            [one] => format!("{}, port {one}", own.name),
            some => format!("{}, ports {}", own.name, some.join(", ")),
        }
    }

    fn speed_words(&self, wires: &[usize]) -> String {
        let mut speeds: Vec<&str> = wires.iter().filter_map(|w| self.f.wires[*w].speed.as_deref()).collect();
        let count = wires.len();
        speeds.dedup();
        match (speeds.as_slice(), count) {
            ([one], 2..) if wires.iter().any(|w| self.f.wires[*w].bond) => {
                format!("{count} \u{d7} {one} as one")
            }
            ([one], 2..) => format!("{count} \u{d7} {one}"),
            ([one], _) => (*one).to_owned(),
            _ if count > 1 => format!("{count} cables"),
            _ => String::new(),
        }
    }

    /// A host with all that hangs on it, over as many rows as it takes. The first block is the
    /// host; the rest are what stands in frames below it and may go on another page.
    pub fn band(&mut self, host: usize, w: f64, from: Dense) -> Vec<Block> {
        self.came.clear();
        let dense = self.density(host, w - 16., from);
        let segs = self.segs(host, dense);
        self.used.insert(host, dense);
        if self.brief {
            let part = |s: &Seg| match &s.kind {
                // Those have pages of their own, where they are named.
                Kind::Many(all) => !all.iter().all(|g| self.f.gear[*g].is_net()),
                Kind::One(g) => self.f.gear[*g].services > 4,
                _ => false,
            };
            if !segs.iter().any(part) {
                self.whole.insert(host);
            }
        }
        let bigs: Vec<usize> =
            segs.iter().filter_map(|s| if let Kind::Big(g) = s.kind { Some(g) } else { None }).collect();
        let mut frames = self.frames(&bigs, w);
        let mut rows = Self::rows(segs, w - 16.);
        let count = rows.len();
        let mut b = Block::sized(w, 0.);
        let mut y = 0.;
        let mut joined: Option<(Vec<Block>, Vec<usize>)> = None;
        for (n, row) in rows.iter_mut().enumerate() {
            let last = n + 1 == count;
            let mut below: Vec<(usize, f64, f64)> = Vec::new();
            if let Some(frame) = frames.first_mut().filter(|_| last) {
                let at = |f: &super::lay::Frame| -> Vec<(usize, f64, f64)> {
                    f.cards.iter().map(|c| (c.0, c.1 - 8., c.2 - 8.)).collect()
                };
                below = at(frame);
                Self::space(row, w - 16., &below);
                // Where there is room beside the machines, they move under their ports.
                let short = |s: &Seg| match s.kind {
                    Kind::Big(g) => below.iter().find(|b| b.0 == g).map_or(0., |b| s.mid() + 18. - b.2),
                    _ => 0.,
                };
                let by = row.iter().map(short).fold(0., f64::max);
                if by > 0. && frame.shift(by, w) {
                    below = at(frame);
                }
            }
            Self::space(row, w - 16., &below);
            let part = if count > 1 { Some(n) } else { None };
            let head = self.face(host, row, w, part);
            let face = head.h;
            b.put(head, 0., y);
            y += face;
            // What hangs there.
            let mut tall = 0f64;
            let mut cards: Vec<(f64, Block, usize)> = Vec::new();
            for (i, seg) in row.iter().enumerate() {
                let made = match &seg.kind {
                    Kind::One(g) => self.small(*g, seg.w - 6.),
                    Kind::Child(g) => self.child(*g, seg.w - 6.),
                    Kind::Many(all) => self.counted(all, seg.w - 6.),
                    _ => continue,
                };
                tall = tall.max(made.h);
                cards.push((seg.x + 8. + 3., made, i));
            }
            let floor = y + LANE + tall;
            // Those the cables reach go straight down into the first row of machines, as long as
            // that stays on the page with what is above it.
            if last && !below.is_empty() {
                let reach = |s: &&Seg| {
                    let Kind::Big(g) = s.kind else { return false };
                    let range = below.iter().find(|c| c.0 == g);
                    range.is_some_and(|(_, from, to)| s.mid() >= from + 10. && s.mid() <= to - 10.)
                };
                let straight: Vec<usize> = row
                    .iter()
                    .filter(reach)
                    .filter_map(|s| if let Kind::Big(g) = s.kind { Some(g) } else { None })
                    .collect();
                if !straight.is_empty() {
                    let placed = self.placed.clone();
                    let left = self.most - floor - 12.;
                    let mut made = self.frame(&frames[0], w, &straight, self.most);
                    if made.len() > 1 || made[0].h > left {
                        // As much of them as there is room for here, and the rest after it.
                        self.placed = placed.clone();
                        let some = left > 260. && left > self.most * 0.4 && left.is_finite();
                        made = if some { self.frame(&frames[0], w, &straight, left) } else { Vec::new() };
                    }
                    if made.first().is_some_and(|b| b.h <= left) {
                        joined = Some((made, straight));
                    } else {
                        self.placed = placed;
                        below.clear();
                    }
                }
            }
            for seg in row.iter() {
                self.lane(&mut b, host, seg, (y, floor), &below);
            }
            for (x, mut card, _) in cards {
                // All of one row are as high as the highest.
                for mark in card.marks.iter_mut().take(1) {
                    if let Shape::Rect { rect, .. } = &mut mark.shape {
                        rect.height = tall;
                    }
                }
                if let Some(spot) = card.spots.first_mut() {
                    spot.at.height = tall;
                }
                b.put(card, x, y + LANE);
            }
            // Where nothing hangs, there are still words under the ports.
            y = if tall > 0. { floor } else { y + if below.is_empty() { 14. } else { LANE } };
            if !last {
                y += 12.;
            }
        }
        b.h = y;
        let mut out = vec![b];
        for (n, frame) in frames.into_iter().enumerate() {
            if let Some((made, straight)) = joined.take().filter(|_| n == 0) {
                // The cables go down into it, so it stays with its host.
                let b = &mut out[0];
                let gap = 12.;
                let top = b.h + gap;
                for seg in rows.last().into_iter().flatten() {
                    if let Kind::Big(g) = seg.kind
                        && straight.contains(&g)
                    {
                        let inset = frame.top(g);
                        self.cables(b, seg, b.h, top + inset, 14.);
                    }
                }
                let mut made = made.into_iter();
                if let Some(block) = made.next() {
                    let h = block.h;
                    b.put(block, 0., top);
                    b.h = top + h;
                }
                out.extend(made);
            } else {
                out.extend(self.frame(&frame, w, &[], self.most));
            }
        }
        out
    }

    /// Every cable of a stretch, side by side about its middle.
    fn cables(&self, b: &mut Block, seg: &Seg, from: f64, to: f64, most: f64) {
        let mid = seg.mid() + 8.;
        if seg.wires.is_empty() || to <= from {
            return;
        }
        let shown = seg.wires.len().min(4);
        let step = 14f64.min(seg.w / shown as f64);
        for (n, wire) in seg.wires.iter().take(shown).enumerate() {
            let x = mid + (n as f64 - (shown as f64 - 1.) / 2.) * step;
            self.cable(b, x, from, to, *wire, most.min(step - 1.).max(2.));
        }
    }

    /// What is between a stretch of ports and what hangs there.
    fn lane(
        &self,
        b: &mut Block,
        host: usize,
        seg: &Seg,
        (y, floor): (f64, f64),
        below: &[(usize, f64, f64)],
    ) {
        let f = self.f;
        let mid = seg.mid() + 8.;
        match &seg.kind {
            Kind::Free => {
                let nets: Vec<usize> =
                    seg.ports.first().map(|p| f.gear[host].ports[*p].nets.clone()).unwrap_or_default();
                let same = seg.ports.iter().all(|p| f.gear[host].ports[*p].nets == nets);
                let net = nets.first().filter(|_| same).map(|n| format!(", {}", f.nets[*n].name));
                let lines = broken(&format!("free{}", net.unwrap_or_default()), seg.w + 8., 2, SMALL);
                for (n, line) in lines.iter().enumerate() {
                    b.text_mid(mid, y + 13. + n as f64 * 11., line, seg.w + 10., SMALL, None);
                }
            }
            Kind::Open(end) => {
                let lines = broken(&format!("to {end}"), seg.w + 8., 2, SMALL);
                for (n, line) in lines.iter().enumerate() {
                    b.text_mid(mid, y + 13. + n as f64 * 11., line, seg.w + 10., SMALL, None);
                }
            }
            Kind::Up => {
                // From above it comes with words of its own.
                let from = seg.wires.first().map(|w| f.wires[*w].far(host).0);
                if let Some(from) = from.filter(|_| f.gear[host].up.is_none()) {
                    let lines = broken(&format!("from {}", f.gear[from].name), seg.w + 6., 2, SMALL);
                    for (n, line) in lines.iter().enumerate() {
                        b.text_mid(mid, y + 13. + n as f64 * 11., line, seg.w + 8., SMALL, None);
                    }
                }
            }
            Kind::Other(g) => {
                let far = seg.wires.first().and_then(|w| f.wires[*w].far(host).1);
                let port = far.map(|p| format!(", {}", f.gear[*g].ports[p].name)).unwrap_or_default();
                let lines = broken(&format!("to {}{port}", f.gear[*g].name), seg.w - 4., 2, SMALL);
                for (n, line) in lines.iter().enumerate() {
                    b.text_mid(mid, y + 13. + n as f64 * 11., line, seg.w - 2., SMALL, None);
                }
            }
            Kind::Big(g) => {
                let range = below.iter().find(|c| c.0 == *g);
                if range.is_some_and(|(_, from, to)| seg.mid() >= from + 10. && seg.mid() <= to - 10.) {
                    self.cables(b, seg, y, floor.max(y + LANE), 14.);
                    self.beside(b, seg, mid, y);
                } else {
                    // It cannot go straight, so both ends say where it goes.
                    self.cables(b, seg, y, y + 7., 10.);
                    let lines = broken(&format!("to {}", f.gear[*g].name), seg.w.max(60.) - 4., 2, SMALL);
                    for (n, line) in lines.iter().enumerate() {
                        b.text_mid(mid, y + 17. + n as f64 * 11., line, seg.w.max(60.), SMALL, None);
                    }
                }
            }
            Kind::One(_) | Kind::Child(_) => {
                self.cables(b, seg, y, y + LANE, 16.);
                self.beside(b, seg, mid, y);
            }
            Kind::Many(all) => {
                // As many as there are, as long as they can be told apart.
                let count = seg.wires.len();
                let room = seg.w - 24.;
                if room / count as f64 >= 5. {
                    let step = (room / count as f64).min(13.);
                    for (n, wire) in seg.wires.iter().enumerate() {
                        let x = mid + (n as f64 - (count as f64 - 1.) / 2.) * step;
                        self.cable(b, x, y, y + LANE, *wire, 4.);
                    }
                } else if let Some(first) = seg.wires.first() {
                    self.cable(b, mid, y, y + LANE, *first, 4.);
                    b.text(mid + 8., y + 16., &format!("{} cables", all.len()), 90., SMALL, None);
                }
            }
        }
    }

    /// How fast a cable is, beside it.
    fn beside(&self, b: &mut Block, seg: &Seg, mid: f64, y: f64) {
        let f = self.f;
        let wire = seg.wires.first().map(|w| &f.wires[*w]);
        let mut text = self.speed_words(&seg.wires);
        if text.is_empty() && wire.is_some_and(|w| w.air) {
            text = "Wi-Fi".into();
        }
        let wide = seg.wires.len().min(4) as f64 * 14. / 2.;
        let off = wide.max(8.) + 3.;
        let room = if matches!(seg.kind, Kind::Big(_)) { 90. } else { seg.w / 2. - off + 14. };
        b.text(mid + off, y + 16., &text, room, SMALL, None);
    }

    /// The host itself, with its row of ports.
    fn face(&mut self, host: usize, row: &[Seg], w: f64, part: Option<usize>) -> Block {
        let f = self.f;
        let own = &f.gear[host];
        let thing = own.thing;
        let top = own.up.is_none() && part.unwrap_or(0) == 0;
        let named = row.iter().any(|s| !s.ports.is_empty());
        let head = if top { 84. } else { 26. };
        let services: Vec<usize> = match thing.filter(|_| part.unwrap_or(0) == 0) {
            Some(thing) => self.listed_on(thing),
            None => Vec::new(),
        };
        let mut b = Block::sized(w, 0.);
        b.card(rect(0., 0., w, 0.), thing);
        let room;
        let mut y: f64;
        if top {
            if let Some(Is::Machine(look)) = thing.map(|t| f.design.things[t].is) {
                b.mark(Shape::Model { look, at: pt(12., 8.), side: 68. }, thing);
            }
            room = if services.is_empty() { w - 106. } else { (w * 0.36).max(230.) };
            let used = b.text(92., 34., &own.name, room, BIG, thing);
            b.text(92. + used + 7., 34., &own.role, room - used - 7., QUIET, None);
            if services.is_empty() {
                b.text_end(w - 12., 18., &self.place_of(host), w * 0.3, QUIET, None);
            }
            self.known(&mut b, Some(host), 92., 50., room);
            let inside: Vec<&str> = own.inside.iter().map(|h| h.1.as_str()).collect();
            b.text(92., 76., &inside.join(" \u{b7} "), room, BODY, None);
            y = head;
            if !services.is_empty() {
                y = y.max(self.beside_head(&mut b, &services, 92. + room + 16., w - 12.) + 8.);
            }
        } else {
            let again = if part.unwrap_or(0) > 0 { ", continued" } else { "" };
            let used = b.text(12., 18., &own.name, w * 0.4, BIG, thing);
            let mut x = 12. + used + 7.;
            // Only where it stands somewhere else than what it hangs on.
            let there = own.up.as_ref().is_none_or(|(up, _)| f.gear[*up].place != own.place);
            let place = if there && self.led != Some(host) { self.place_of(host) } else { String::new() };
            let said = [own.role.as_str(), &place].into_iter().filter(|t| !t.is_empty());
            let role = said.collect::<Vec<_>>().join(", ");
            let hangs = self.hangs(host);
            let from = if hangs.is_empty() || part.unwrap_or(0) > 0 || self.led == Some(host) {
                String::new()
            } else {
                let wires = own.up.as_ref().map(|u| u.1.clone()).unwrap_or_default();
                let speed = self.speed_words(&wires);
                format!("from {hangs}{}{speed}", if speed.is_empty() { "" } else { " \u{b7} " })
            };
            let taken = if from.is_empty() { 0. } else { DIM.width(&from).min(w * 0.4) + 12. };
            b.text_end(w - 12., 18., &from, taken, DIM, None);
            // On a narrow page the two would meet, and where it comes from says more.
            let room = (w - 12. - taken - x).min(220.);
            if room > 24. {
                x += b.text(x, 18., &format!("{role}{again}"), room, QUIET, None) + 12.;
            }
            if part.unwrap_or(0) == 0 {
                self.known_in_line(&mut b, host, x, 18., w - x - taken - 12.);
            }
            y = head;
            if !services.is_empty() {
                y = self.along(&mut b, &services, 12., y, w - 24.);
            }
        }
        b.spot(
            rect(0., 0., w, y),
            What::Thing(thing.unwrap_or(0)),
            self.say_gear(Some(host), thing.unwrap_or(0)),
        );
        if named || !row.is_empty() {
            for seg in row {
                self.ports(&mut b, host, seg, y, named);
                if seg.kind == Kind::Up {
                    let ups = self.steps(seg);
                    self.came.extend(ups);
                }
            }
            y += if named { FACE - 26. } else { 14. };
        }
        if let Some(super::marks::Mark { shape: Shape::Rect { rect, .. }, .. }) = b.marks.first_mut() {
            rect.height = y;
        }
        b.h = y;
        b
    }

    /// Where the cables of a stretch are, from left to right.
    fn steps(&self, seg: &Seg) -> Vec<(f64, usize)> {
        let count = seg.wires.len();
        let step = if seg.ports.len() == count { (seg.w / count.max(1) as f64).min(62.) } else { 14. };
        let x = |n: usize| seg.mid() + 8. + (n as f64 - (count as f64 - 1.) / 2.) * step;
        seg.wires.iter().enumerate().map(|(n, w)| (x(n), *w)).collect()
    }

    /// A host that only leads to the next: what it is, its ports, and what runs on it, beside
    /// each other.
    pub fn lead(&mut self, host: usize, w: f64) -> Block {
        let f = self.f;
        let own = &f.gear[host];
        let thing = own.thing;
        let services: Vec<usize> = thing.map(|t| self.listed_on(t)).unwrap_or_default();
        let count = own.ports.len();
        // With nothing to show beside its name it is a line, and not a hall.
        let low = count == 0 && services.is_empty() && !f.bands.first().is_some_and(|b| *b == host);
        let high = if low { 58. } else { 104. };
        let mut b = Block::sized(w, high);
        b.card(rect(0., 0., w, high), thing);
        if let Some(Is::Machine(look)) = thing.map(|t| f.design.things[t].is) {
            let side = if low { 46. } else { 72. };
            b.mark(Shape::Model { look, at: pt(12., (high - side) / 2.), side }, thing);
        }
        if services.is_empty() {
            b.text_end(w - 12., if low { 34. } else { 18. }, &self.place_of(host), w * 0.3, QUIET, None);
        }
        let line = if low { 26. } else { 40. };
        let small = count > 8;
        let step = if small { 14. } else { 46. };
        let ports = (count as f64 * step).min(w * 0.3);
        let room = (w - 96. - ports - 40.).min(300.);
        let used = b.text(96., line, &own.name, room, BIG, thing);
        b.text(96. + used + 7., line, &own.role, room - used - 7., QUIET, None);
        self.known(&mut b, Some(host), 96., line + 16., room);
        if !low {
            let inside: Vec<&str> = own.inside.iter().map(|h| h.1.as_str()).collect();
            b.text(96., line + 44., &inside.join(" \u{b7} "), room, BODY, None);
        }
        let left = 96. + room + 14.;
        for port in 0..count {
            let x = left + (port as f64 + 0.5) * step;
            if x > left + ports {
                break;
            }
            let wire = own.wires.iter().copied().find(|w| f.wires[*w].near(host) == Some(port));
            self.socket(&mut b, x, 40., Some((host, port)), wire, small);
            if !small {
                b.text_mid(x, 35., &own.ports[port].name, step - 2., SMALL, None);
            }
        }
        let say = self.say_gear(Some(host), thing.unwrap_or(0));
        let mut h: f64 = high;
        b.spot(rect(0., 0., left - 8., h), What::Thing(thing.unwrap_or(0)), say);
        if !services.is_empty() {
            let from = left + ports + if count > 0 { 20. } else { 0. };
            h = h.max(self.beside_head(&mut b, &services, from, w - 6.) + 8.);
        }
        if let Some(super::marks::Mark { shape: Shape::Rect { rect, .. }, .. }) = b.marks.first_mut() {
            rect.height = h;
        }
        b.h = h;
        b
    }

    /// The services of a host, beside its name.
    fn beside_head(&self, b: &mut Block, services: &[usize], x: f64, to: f64) -> f64 {
        let columns = (((to - x) / 200.).floor() as usize).max(1);
        let cw = (to - x) / columns as f64;
        let mut y = 10.;
        for row in services.chunks(columns) {
            let mut high = 0f64;
            for (c, own) in row.iter().enumerate() {
                let made = self.service(*own, "", cw - 14.);
                high = high.max(made.h);
                b.put(made, x + c as f64 * cw, y);
            }
            y += high;
        }
        y
    }

    /// The same in lines of names, for one that has little room.
    fn along(&self, b: &mut Block, services: &[usize], x: f64, y: f64, w: f64) -> f64 {
        let (mut at, mut y) = (x, y);
        for own in services {
            let name = self.name(*own);
            let need = 20. + BODY.width(&name) + 14.;
            if at + need > x + w && at > x {
                (at, y) = (x, y + 18.);
            }
            self.symbol(b, *own, at, y, 14.);
            let used = b.text(at + 19., y + 11., &name, w - 20., BODY, Some(*own));
            b.spot(rect(at, y - 2., used + 22., 17.), What::Thing(*own), self.say(*own));
            at += need;
        }
        y + 20.
    }

    pub fn known_in_line(&self, b: &mut Block, gear: usize, x: f64, y: f64, room: f64) {
        let own = &self.f.gear[gear];
        let used = b.text(x, y, &own.address, room, CODE, None);
        let x = if used > 0. { x + used + 10. } else { x };
        let host = b.text(x, y, &own.host, room - used - 10., DIM, None);
        let (x, used) = if host > 0. { (x + host + 10., used + host + 10.) } else { (x, used) };
        let words: Vec<&str> =
            [own.made.as_str()].into_iter().chain(self.notes(gear)).filter(|t| !t.is_empty()).collect();
        let said = b.text(x, y, &words.join(" \u{b7} "), room - used - 10., QUIET, None);
        let (x, used) = if said > 0. { (x + said + 10., used + said + 10.) } else { (x, used) };
        self.air(b, own, x, y, room - used - 10.);
    }

    /// The ports of one stretch.
    fn ports(&self, b: &mut Block, host: usize, seg: &Seg, y: f64, named: bool) {
        let f = self.f;
        let own = &f.gear[host];
        let mid = seg.mid() + 8.;
        if seg.ports.is_empty() {
            // A cable that is known, in a port that nobody has written down.
            let count = seg.wires.len().clamp(1, 24);
            let step = ((seg.w - 24.) / count as f64).min(13.);
            let top = if named { y + 14. + 12. } else { y + 6. };
            for (n, wire) in seg.wires.iter().take(count).enumerate() {
                let x = mid + (n as f64 - (count as f64 - 1.) / 2.) * step;
                b.mark(Shape::Dot { at: pt(x, top), r: 3.6, tone: self.tone(&f.wires[*wire].nets) }, None);
            }
            return;
        }
        let wire_at = |port: usize| own.wires.iter().copied().find(|w| f.wires[*w].near(host) == Some(port));
        let count = seg.ports.len();
        let name = |p: usize| own.ports[p].name.as_str();
        // Large ones as long as there is room for them and their names.
        let large = seg.w / count as f64 >= 44. && !(seg.kind == Kind::Free && count > 2);
        if large {
            let step = (seg.w / count as f64).min(62.);
            for (n, port) in seg.ports.iter().enumerate() {
                let x = mid + (n as f64 - (count as f64 - 1.) / 2.) * step;
                b.text_mid(x, y + 10., name(*port), step - 2., SMALL, None);
                self.socket(b, x, y + 14., Some((host, *port)), wire_at(*port), false);
            }
            return;
        }
        if seg.kind == Kind::Free && (seg.w - 8.) / (count as f64) < 11. {
            // Too many to draw one by one, and nothing is in any of them.
            let wide = seg.w - 14.;
            let shape = Shape::Rect {
                rect: rect(mid - wide / 2., y + 21., wide, 10.),
                radius: 2.,
                fill: Some(Tone::Wash),
                edge: Some((Tone::Edge, 1.2)),
                dashed: false,
            };
            b.mark(shape, None);
            let words = format!("{} to {}", name(seg.ports[0]), name(seg.ports[count - 1]));
            b.text_mid(mid, y + 10., &words, seg.w + 4., SMALL, None);
            return;
        }
        let shown = count.min(((seg.w - 8.) / 11.).floor().max(1.) as usize);
        let step = ((seg.w - 8.) / shown as f64).min(14.);
        for (n, port) in seg.ports.iter().take(shown).enumerate() {
            let x = mid + (n as f64 - (shown as f64 - 1.) / 2.) * step;
            self.socket(b, x, y + 14., Some((host, *port)), wire_at(*port), true);
        }
        let (first, last) = (name(seg.ports[0]), name(seg.ports[count - 1]));
        let words = if count == 1 { first.to_owned() } else { format!("{first} to {last}") };
        b.text_mid(mid, y + 10., &words, seg.w - 2., SMALL, None);
    }

    // ---- what hangs there ---------------------------------------------------------------

    /// One small thing.
    pub fn small(&self, gear: usize, w: f64) -> Block {
        let f = self.f;
        let own = &f.gear[gear];
        let me = own.thing;
        let mut b = Block::sized(w, 0.);
        b.card(rect(0., 0., w, 0.), me);
        let room = w - 16.;
        let mut y = 8.;
        if let Some(look) =
            me.and_then(|t| if let Is::Machine(look) = f.design.things[t].is { Some(look) } else { None })
        {
            b.mark(Shape::Model { look, at: pt(6., 4.), side: 42. }, me);
            y = 46.;
        }
        // The networks it is in, where its cable does not say.
        let wires = own.up.as_ref().map(|u| u.1.as_slice()).unwrap_or_default();
        y += 10.;
        y += b.lines((8., y), &own.name, room, 6, NAME, me) - 1.;
        if b.text(8., y, &own.role, room, QUIET, None) > 0. {
            y += 12.5;
        }
        if b.text(8., y, &own.address, room, CODE, None) > 0. {
            y += 12.5;
        }
        if b.text(8., y, &own.host, room, DIM, None) > 0. {
            y += 12.5;
        }
        // What is inside it, as short as it goes.
        if !own.inside.is_empty() {
            let words: Vec<&str> = own.inside.iter().map(|h| h.1.as_str()).collect();
            y += b.lines((8., y), &words.join(" \u{b7} "), room, 3, QUIET, None);
        }
        for (name, net) in own.wifi.iter().take(5) {
            let net_name = net.map(|n| f.nets[n].name.as_str()).unwrap_or_default();
            b.mark(
                Shape::Dot { at: pt(11., y - 3.5), r: 3., tone: net.map_or(Tone::Cable, Tone::Net) },
                None,
            );
            let wide =
                if net_name.eq_ignore_ascii_case(name) { 0. } else { QUIET.width(net_name).min(room * 0.45) };
            b.text(18., y, name, room - 14. - wide, BODY, None);
            if wide > 0. {
                b.text_end(w - 8., y, net_name, wide + 2., QUIET, None);
            }
            y += 13.;
        }
        for (n, note) in self.notes(gear).enumerate() {
            let mono = note.contains('.') && !note.contains(' ');
            let most = if n == 0 { 2 } else { 1 };
            y += b.lines((8., y), note, room, most, if mono { DIM } else { QUIET }, None);
        }
        // "Kestrel K-9" says no more than a name "K-9" does.
        if !own.made.is_empty() && !own.name.contains(&own.made) && !own.made.ends_with(&own.name) {
            y += b.lines((8., y), &own.made, room, 2, QUIET, None);
        }
        if wires.iter().any(|w| f.wires[*w].power) {
            y += b.lines((8., y), "power over the cable", room, 2, BODY, None);
        }
        // Joined a second way.
        let up = own.up.as_ref().map(|u| u.0);
        let mut told = Vec::new();
        let others = own.wires.iter().map(|w| f.wires[*w].far(gear).0);
        let others = others
            .filter(|far| Some(*far) != up && f.gear[*far].up.as_ref().is_none_or(|(at, _)| *at != gear));
        let others: std::collections::HashSet<usize> = others.collect();
        for wire in own.wires.iter().map(|w| &f.wires[*w]) {
            let (far, port) = wire.far(gear);
            if Some(far) == up
                || f.gear[far].up.as_ref().is_some_and(|(at, _)| *at == gear)
                || told.contains(&far)
            {
                continue;
            }
            told.push(far);
            if others.len() > 3 {
                y += b.lines(
                    (8., y),
                    &format!("also joined to {}", f.kinds(others.iter().copied())),
                    room,
                    3,
                    QUIET,
                    None,
                );
                break;
            }
            if told.len() <= 3 {
                let port = port.map(|p| format!(", {}", f.gear[far].ports[p].name)).unwrap_or_default();
                b.text(8., y, &format!("also {}{port}", f.gear[far].name), room, QUIET, None);
                y += 12.5;
            }
        }
        if self.places_differ
            && let Some(place) = self.place_words(own, up)
        {
            b.text(8., y, &place, room, QUIET, None);
            y += 12.5;
        }
        if !own.down.is_empty() {
            y = self.clients(&mut b, own, y, w);
        }
        if let Some(thing) = me.filter(|_| own.services > 0) {
            y += 2.;
            let all = self.listed_on(thing);
            if self.brief || all.len() > 4 {
                b.text(8., y, &names::plural(own.services, "service"), room, BODY, None);
                y += 12.5;
            } else {
                for own in all {
                    self.symbol(&mut b, own, 8., y - 9., 13.);
                    b.text(25., y + 1., &self.name(own), room - 17., BODY, Some(own));
                    let at = rect(6., y - 10., w - 12., 15.);
                    b.spot(at, What::Thing(own), self.say(own));
                    y += 15.5;
                    // On the least of pages it is left out, and the page says so.
                    let needs = self.needs(own);
                    if !needs.is_empty() && !self.tight {
                        let most = if self.short { 1 } else { 2 };
                        let words = format!("{NEEDS}{needs}");
                        y += b.lines((25., y - 2.), &words, room - 17., most, QUIET, Some(own)) + 1.;
                    }
                }
            }
        }
        b.h = y - 3.;
        // The card itself comes first, and what is in it after that.
        let words = me.map(|t| self.say_gear(Some(gear), t)).unwrap_or_else(|| own.name.clone());
        let at = rect(0., 0., w, b.h);
        b.spots.insert(0, super::marks::Spot { at, what: What::Thing(me.unwrap_or(0)), asks: false, words });
        b
    }

    /// The name of the place of a host, where there are several.
    fn place_of(&self, host: usize) -> String {
        let place = self.f.places.get(self.f.gear[host].place).filter(|_| self.places_differ);
        place.cloned().unwrap_or_default()
    }

    /// Where it stands, when that is another place than what it hangs on.
    fn place_words(&self, own: &Gear, up: Option<usize>) -> Option<String> {
        let place = self.f.places.get(own.place).filter(|p| !p.is_empty())?;
        let there = up.map(|u| self.f.gear[u].place);
        (there != Some(own.place)).then(|| place.rsplit(", ").next().unwrap_or(place).to_owned())
    }

    /// Who is on an access point.
    fn clients(&self, b: &mut Block, own: &Gear, y: f64, w: f64) -> f64 {
        let f = self.f;
        let mut y = y;
        b.text(8., y, "on its Wi-Fi", w - 16., QUIET, None);
        y += 12.5;
        let most = if own.down.len() > 4 { 3 } else { 4 };
        for one in own.down.iter().take(most) {
            let far = &f.gear[*one];
            b.text(8., y, &far.name, w - 16., BODY, far.thing);
            if let Some(thing) = far.thing {
                b.spot(rect(6., y - 9., w - 12., 12.), What::Thing(thing), self.say_gear(Some(*one), thing));
            }
            y += 12.5;
        }
        if own.down.len() > most {
            b.text(8., y, &format!("and {} more", own.down.len() - most), w - 16., QUIET, None);
            y += 12.5;
        }
        y
    }

    /// Something that passes the network on and is drawn below, or on a page of its own.
    fn child(&self, gear: usize, w: f64) -> Block {
        let f = self.f;
        let own = &f.gear[gear];
        let me = own.thing;
        let mut b = Block::sized(w, 0.);
        b.card(rect(0., 0., w, 0.), me);
        if let Some(Is::Machine(look)) = me.map(|t| f.design.things[t].is) {
            b.mark(Shape::Model { look, at: pt(6., 3.), side: 40. }, me);
        }
        let mut y = 55.;
        y += b.lines((8., y), &own.name, w - 16., 2, NAME, me) - 1.;
        if b.text(8., y, &own.role, w - 16., QUIET, None) > 0. {
            y += 12.5;
        }
        if b.text(8., y, &own.address, w - 16., CODE, None) > 0. {
            y += 12.5;
        }
        let kinds = f.kinds(self.under(gear));
        y += b.lines((8., y), &kinds, w - 16., 3, BODY, None);
        let here = if self.brief {
            0
        } else {
            own.up.as_ref().and_then(|u| self.page_of.get(&u.0)).copied().unwrap_or(self.over)
        };
        let to = match self.page_of.get(&gear) {
            Some(page) if *page != here => format!("\u{2192} page {}", page + 1),
            _ => "\u{2193} below".into(),
        };
        b.text(8., y, &to, w - 16., QUIET, None);
        y += 12.5;
        b.h = y - 3.;
        let words = me.map(|t| self.say_gear(Some(gear), t)).unwrap_or_default();
        b.spot(rect(0., 0., w, b.h), What::Thing(me.unwrap_or(0)), words);
        b
    }

    /// Everything that hangs on something in the end, without what only passes on.
    pub fn under(&self, gear: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut next = self.f.gear[gear].down.clone();
        while let Some(at) = next.pop() {
            next.extend(&self.f.gear[at].down);
            out.push(at);
        }
        out
    }

    /// Several things that are counted, and can be opened on the screen.
    pub fn counted(&mut self, all: &[usize], w: f64) -> Block {
        let f = self.f;
        let first = &f.gear[all[0]];
        let mut b = Block::sized(w, 0.);
        // Of what is counted together, the one with the most ways out stands for all: when it is
        // cut off, so are the others.
        let firm = all.iter().max_by_key(|g| f.gear[**g].wires.len()).and_then(|g| f.gear[*g].thing);
        b.card(rect(0., 0., w, 0.), firm);
        let words = f.kinds(all.iter().copied());
        let one = f.gear[all[0]].thing.map(|t| f.design.things[t].is);
        let x = if let Some(Is::Machine(look)) = one {
            b.mark(Shape::Model { look, at: pt(6., 4.), side: 40. }, None);
            52.
        } else {
            8.
        };
        // What they are, when they are all the same and somebody has said it.
        let same = all.iter().all(|g| f.gear[*g].kind == first.kind);
        let shown: Vec<&str> = words.split(", ").collect();
        let mut y = 18.;
        for line in shown.iter().take(3) {
            y += b.lines((x, y), line, w - x - 8., 2, NAME, firm);
        }
        if shown.len() > 3 {
            b.text(x, y, &format!("and {} other kinds", shown.len() - 3), w - x - 8., QUIET, None);
            y += 12.5;
        }
        let mut nets: Vec<usize> = all.iter().flat_map(|g| f.gear[*g].nets.clone()).collect();
        nets.sort_unstable();
        nets.dedup();
        if same && !nets.is_empty() && f.nets.len() > 1 {
            let names: Vec<&str> = nets.iter().map(|n| f.nets[*n].name.as_str()).collect();
            let words = if names.len() > 4 { format!("{} networks", names.len()) } else { names.join(", ") };
            b.text(x, y, &words, w - x - 8., QUIET, None);
            y += 12.5;
        }
        let dark = all.iter().filter(|g| f.gear[**g].thing.is_some_and(|t| f.design.is_dark(t))).count();
        if dark > 0 {
            let words = if dark == all.len() { "no power".into() } else { format!("{dark} without power") };
            b.text(x, y, &words, w - x - 8., QUIET, None);
            y += 12.5;
        }
        y = y.max(56.);
        let mut own: Vec<usize> = all.to_vec();
        own.sort_by(|a, b| natural(&f.gear[*a].name, &f.gear[*b].name));
        if self.roomy && all.len() > 7 {
            // One by one, down and then across.
            let columns = ((w / 210.).floor() as usize).max(1);
            let rows = own.len().div_ceil(columns);
            let cw = w / columns as f64;
            for (n, g) in own.iter().enumerate() {
                let (x, y) = (8. + (n / rows) as f64 * cw, y + (n % rows) as f64 * 14.);
                let g = &f.gear[*g];
                let taken = CODE.width(&g.address) + 6.;
                b.text(x, y, &g.name, cw - 16. - taken, BODY, g.thing);
                b.text_end(x + cw - 16., y, &g.address, taken, DIM, None);
            }
            y += rows as f64 * 14.;
        } else {
            let names: Vec<&str> = own.iter().map(|g| f.gear[*g].name.as_str()).collect();
            y += b.lines((8., y), &runs(&names).join(", "), w - 16., 2, QUIET, None);
        }
        // Joined to something else as well, all of them alike.
        let others = |g: usize| -> Vec<usize> {
            let up = f.gear[g].up.as_ref().map(|u| u.0);
            let far = f.gear[g].wires.iter().map(|w| f.wires[*w].far(g).0);
            let mut far: Vec<usize> = far.filter(|o| Some(*o) != up && !f.gear[g].down.contains(o)).collect();
            far.sort_unstable();
            far.dedup();
            far
        };
        let second = others(all[0]);
        if (1..=2).contains(&second.len()) && all.iter().all(|g| others(*g) == second) {
            let names: Vec<&str> = second.iter().map(|o| f.gear[*o].name.as_str()).collect();
            let words = format!("each also joined to {}", names.join(" and "));
            y += b.lines((8., y), &words, w - 16., 2, QUIET, None);
        }
        let services: usize = all.iter().map(|g| f.gear[*g].services).sum();
        if services > 0 {
            b.text(8., y, &names::plural(services, "service"), w - 16., BODY, None);
            y += 12.5;
        }
        b.h = y - 3.;
        let group = self.group(all.iter().filter_map(|g| f.gear[*g].thing).collect());
        b.spot(rect(0., 0., w, b.h), What::Group(group), words);
        b
    }
}

/// Names that only count on are said by the first and the last: "Desk 1 to 12".
fn runs(names: &[&str]) -> Vec<String> {
    // What stands before the last number, the number, and what stands after it.
    fn split(name: &str) -> Option<(&str, &str, &str)> {
        let end = name.rfind(|c: char| c.is_ascii_digit())? + 1;
        let start = name[..end]
            .rfind(|c: char| !c.is_ascii_digit())
            .map_or(0, |i| i + name[i..].chars().next().map_or(1, char::len_utf8));
        Some((&name[..start], &name[start..end], &name[end..]))
    }
    let next = |a: &str, b: &str| -> bool {
        let (Some(a), Some(b)) = (split(a), split(b)) else { return false };
        let number = |t: &str| t.parse::<u64>().ok();
        let padded = |t: &str| t.len() > 1 && t.starts_with('0');
        a.0 == b.0
            && a.2 == b.2
            && number(a.1).and_then(|n| n.checked_add(1)).is_some_and(|n| Some(n) == number(b.1))
            && (a.1.len() == b.1.len() || !padded(a.1))
    };
    let mut out = Vec::new();
    let mut from = 0;
    while from < names.len() {
        let mut to = from;
        while to + 1 < names.len() && next(names[to], names[to + 1]) {
            to += 1;
        }
        match split(names[to]).filter(|_| to - from >= 2) {
            Some((_, last, "")) => out.push(format!("{} to {last}", names[from])),
            Some(_) => out.push(format!("{} to {}", names[from], names[to])),
            None => out.extend(names[from..=to].iter().map(|n| (*n).to_owned())),
        }
        from = to + 1;
    }
    out
}

#[test]
fn names_that_count_on_are_said_by_the_first_and_the_last() {
    let said = |names: &[&str]| runs(names).join(", ");
    assert_eq!(said(&["Desk 1", "Desk 2", "Desk 3", "Till"]), "Desk 1 to 3, Till");
    assert_eq!(said(&["A09-a", "A10-a", "A11-a"]), "A09-a to A11-a");
    assert_eq!(said(&["Desk 1", "Desk 2", "Desk 4"]), "Desk 1, Desk 2, Desk 4");
    assert_eq!(
        said(&["\u{e9}1\u{e9}", "\u{e9}2\u{e9}", "7", "99999999999999999999"]),
        "\u{e9}1\u{e9}, \u{e9}2\u{e9}, 7, 99999999999999999999"
    );
}
