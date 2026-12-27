//! Puts the parts of the Sheet on pages. A small design fills its one page with large type. One
//! that does not fit is told as a whole first, and then a place at a time. Type never gets
//! smaller to make room.

use std::collections::{HashMap, HashSet};

use nexmap_running::plan::{Is, Key};

use super::{
    Sheet, SheetOptions,
    band::{Dense, width_of},
    marks::{
        BIG, BODY, Block, CODE, DIM, NAME, QUIET, SMALL, Shape, Spot, Style, Tone, What, broken, pt, rect,
    },
    read::Facts,
    stops::{Tolls, cut_words},
};
use crate::{document::natural, names, progress};

pub const MARGIN: f64 = 24.;
const FOOT: f64 = 18.;
const GAP: f64 = 14.;
/// How much larger than the least a page may be drawn, the largest first.
const SCALES: [f64; 12] = [2.6, 2.4, 2.2, 2., 1.85, 1.7, 1.55, 1.42, 1.3, 1.2, 1.1, 1.];
/// Pages of one design. Past that, more of them help nobody.
const MOST_PAGES: usize = 160;
const LINE: f64 = 13.8;

const TITLE: Style = Style { size: 25., ..BIG };

pub struct Lay<'a> {
    pub f: &'a Facts,
    pub groups: Vec<Vec<usize>>,
    /// Services take a line each.
    pub tight: bool,
    /// Only what a whole design needs to be understood.
    pub brief: bool,
    pub places_differ: bool,
    /// The page that each host stands on, when that is known.
    pub page_of: HashMap<usize, usize>,

    /// How high a card may be at most.
    pub most: f64,
    /// Where the cables from above come into the host that was drawn last.
    pub came: Vec<(f64, usize)>,
    /// The host that is drawn right under what leads to it, which so need not be said.
    pub led: Option<usize>,
    /// How much is counted together on each host as it was drawn last.
    pub used: HashMap<usize, Dense>,
    /// Hosts of which the overview leaves nothing out.
    pub whole: HashSet<usize>,
    /// The overview has all the addresses.
    told: bool,
    /// And what runs on no machine of the design.
    elsewhere_told: bool,
    bands: HashSet<usize>,
    /// Batteries that stand in a frame already.
    pub placed: HashSet<usize>,
    /// Kept free at the top right of the first page.
    logo_room: f64,
}

/// Whether hosts with little on them stand beside each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pairs {
    No,
    /// As long as each shows as much as it would alone.
    Whole,
    /// Also when things of a kind are counted for it.
    Tight,
}

/// A row of machines, in the frames of their places.
pub struct Frame {
    /// Each with its left and its right edge.
    pub cards: Vec<(usize, f64, f64)>,
    /// Places, by the cards from and to which they reach.
    groups: Vec<(String, usize, usize)>,
}

impl Frame {
    /// Moves everything to the right, as long as it stays on the page. Whether it did.
    pub fn shift(&mut self, by: f64, w: f64) -> bool {
        let pad = if self.groups.last().is_some_and(|g| !g.0.is_empty()) { 10. } else { 0. };
        let end = self.cards.last().map_or(0., |c| c.2) + pad;
        let step = by.min(w - end).max(0.);
        for card in &mut self.cards {
            card.1 += step;
            card.2 += step;
        }
        step > 0.
    }

    /// How far below the frame its cards begin.
    pub fn top(&self, gear: usize) -> f64 {
        let at = self.cards.iter().position(|c| c.0 == gear).unwrap_or(0);
        let named = self.groups.iter().any(|g| at >= g.1 && at <= g.2 && !g.0.is_empty());
        if named { 14. } else { 0. }
    }
}

impl<'a> Lay<'a> {
    pub fn new(f: &'a Facts) -> Self {
        let lines: HashSet<usize> = f.ways.iter().flat_map(|w| w.chain.clone()).collect();
        let used = f.gear.iter().enumerate().filter(|(i, _)| !lines.contains(i));
        let used: HashSet<usize> = used.map(|(_, g)| g.place).collect();
        Self {
            f,
            groups: Vec::new(),
            tight: false,
            brief: false,
            places_differ: used.len() > 1,
            page_of: HashMap::new(),

            most: f64::INFINITY,
            came: Vec::new(),
            led: None,
            used: HashMap::new(),
            whole: HashSet::new(),
            told: false,
            elsewhere_told: false,
            bands: f.bands.iter().copied().collect(),
            placed: HashSet::new(),
            logo_room: 0.,
        }
    }

    pub fn is_band(&self, gear: usize) -> bool {
        self.bands.contains(&gear)
    }

    pub fn group(&mut self, things: Vec<usize>) -> usize {
        self.groups.push(things);
        self.groups.len() - 1
    }

    // ---- machines in their places -------------------------------------------------------

    /// Puts machines side by side, each as wide as what is in it asks for.
    pub fn frames(&self, bigs: &[usize], w: f64) -> Vec<Frame> {
        let mut out = Vec::new();
        let mut rest: Vec<usize> = bigs.to_vec();
        const BETWEEN: f64 = 10.;
        while !rest.is_empty() {
            let least = Self::wide_enough(1);
            let across = (((w - 20. + BETWEEN) / (least + BETWEEN)).floor() as usize).max(1);
            let row: Vec<usize> = rest.drain(..rest.len().min(across)).collect();
            let place = |g: usize| {
                let name = self.f.places.get(self.f.gear[g].place).cloned().unwrap_or_default();
                if self.places_differ { name } else { String::new() }
            };
            let mut groups: Vec<(String, usize, usize)> = Vec::new();
            for (i, g) in row.iter().enumerate() {
                let name = place(*g);
                match groups.last_mut() {
                    Some(last) if last.0 == name => last.2 = i,
                    _ => groups.push((name, i, i)),
                }
            }
            let pads: f64 = groups.iter().map(|g| if g.0.is_empty() { 0. } else { 20. }).sum();
            let room = w - pads - BETWEEN * (row.len() as f64 - 1.);
            let things: Vec<usize> = row.iter().map(|g| self.f.gear[*g].thing.unwrap_or(0)).collect();
            let mut columns = vec![1usize; row.len()];
            let height = |i: usize, c: usize| self.machine_height(things[i], Self::wide_enough(c));
            let mut heights: Vec<f64> = (0..row.len()).map(|i| height(i, 1)).collect();
            let wide = |columns: &[usize]| columns.iter().map(|c| Self::wide_enough(*c)).sum::<f64>();
            // The highest gets another column for as long as there is room and it helps.
            let mut full = vec![false; row.len()];
            loop {
                let next = (0..row.len()).filter(|i| !full[*i]);
                let Some(i) = next.max_by(|a, b| heights[*a].total_cmp(&heights[*b])) else { break };
                columns[i] += 1;
                let lower = height(i, columns[i]);
                if wide(&columns) > room || columns[i] > 7 || lower > heights[i] - 14. {
                    columns[i] -= 1;
                    full[i] = true;
                } else {
                    heights[i] = lower;
                }
            }
            let spare = (room - wide(&columns)).max(0.);
            // A little room is shared out. Where there is much, a card does not grow without end.
            let count: usize = columns.iter().sum();
            let each = (spare / count as f64).min(90.);
            let mut x = 0.;
            let mut cards = Vec::new();
            for (n, g) in row.iter().enumerate() {
                let named = |at: usize| groups.iter().any(|g| g.1 == at && !g.0.is_empty());
                let ends = |at: usize| groups.iter().any(|g| g.2 == at && !g.0.is_empty());
                if named(n) {
                    x += 10.;
                }
                let own = Self::wide_enough(columns[n]) + each * columns[n] as f64;
                cards.push((*g, x, x + own));
                x += own + BETWEEN + if ends(n) { 10. } else { 0. };
            }
            out.push(Frame { cards, groups });
        }
        out
    }

    /// Draws a row of machines. Those the cables do not reach say what they hang on.
    pub fn frame(&mut self, frame: &Frame, w: f64, straight: &[usize]) -> Vec<Block> {
        let mut parts: Vec<Vec<Block>> = Vec::new();
        for (g, from, to) in &frame.cards {
            let thing = self.f.gear[*g].thing.unwrap_or(0);
            parts.push(self.machine(Some(*g), thing, to - from, self.most - 60.));
        }
        let mut out = Vec::new();
        let turns = parts.iter().map(Vec::len).max().unwrap_or(0);
        for turn in 0..turns {
            let tall = parts.iter().filter_map(|p| p.get(turn)).map(|b| b.h).fold(0., f64::max);
            let mut b = Block::sized(w, 0.);
            let mut h = 0f64;
            for (name, from, to) in &frame.groups {
                let named = !name.is_empty();
                let top = if named { 14. } else { 0. };
                let (x0, x1) = (frame.cards[*from].1, frame.cards[*to].2);
                let mut y = top;
                for i in *from..=*to {
                    let (g, x, _) = frame.cards[i];
                    let Some(card) = parts[i].get(turn).cloned() else { continue };
                    let mut card = card;
                    if let Some(Shape::Rect { rect, .. }) = card.marks.first_mut().map(|m| &mut m.shape) {
                        rect.height = tall;
                    }
                    let hangs =
                        if straight.contains(&g) || turn > 0 { String::new() } else { self.joined(g) };
                    if !hangs.is_empty() {
                        let room = (card.w - 90.).max(60.);
                        card.text_end(card.w - 12., 14., &hangs, room, SMALL, None);
                    }
                    b.put(card, x, top);
                }
                y += tall;
                // A battery that only feeds what stands here stands here as well.
                let here: Vec<usize> = (*from..=*to).map(|i| frame.cards[i].0).collect();
                let last = turn + 1 == turns;
                let mut own: Vec<usize> = (0..self.f.batteries.len())
                    .filter(|u| last && !self.placed.contains(u))
                    .filter(|u| {
                        let battery = &self.f.batteries[*u];
                        !battery.feeds.is_empty() && battery.feeds.iter().all(|(g, _)| here.contains(g))
                    })
                    .collect();
                let across = if own.len() > 1 && x1 - x0 > 1000. { 2 } else { 1 };
                let each = (x1 - x0 + 10.) / across as f64 - 10.;
                if y + own.len().div_ceil(across) as f64 * 55. + 10. > self.most {
                    // No room for them here. They have a place of their own further down.
                    own.clear();
                }
                for (n, pair) in own.chunks(across).enumerate() {
                    y += 9.;
                    let mut high = 0f64;
                    for (c, u) in pair.iter().enumerate() {
                        self.placed.insert(*u);
                        let made = self.battery(*u, each);
                        high = high.max(made.h);
                        let left = x0 + c as f64 * (each + 10.);
                        for (g, _) in &self.f.batteries[*u].feeds {
                            let card = frame.cards.iter().find(|c| c.0 == *g).filter(|_| n == 0);
                            // Its cord goes straight down, where it stands under what it feeds.
                            if let Some(card) = card {
                                let (from, to) = (card.1.max(left) + 12., card.2.min(left + each) - 12.);
                                if to > from {
                                    let mid = (card.1 + card.2) / 2.;
                                    let mid = mid.clamp(from, to);
                                    b.line(pt(mid, y - 9.), pt(mid, y), 4., Tone::Ink, false, None);
                                }
                            }
                        }
                        b.put(made, left, y);
                    }
                    y += high;
                }
                if named {
                    y += 10.;
                    b.place(rect(x0 - 10., 0., x1 - x0 + 20., y), name);
                }
                h = h.max(y);
            }
            b.h = h;
            out.push(b);
        }
        out
    }

    /// What something hangs on, for where no cable can be followed to it.
    fn joined(&self, gear: usize) -> String {
        let hangs = self.hangs(gear);
        if hangs.is_empty() { hangs } else { format!("on {hangs}") }
    }

    /// A UPS, what is in it, and what that is good for.
    fn battery(&self, at: usize, w: f64) -> Block {
        let battery = &self.f.batteries[at];
        let own = &self.f.gear[battery.gear];
        let me = own.thing;
        let mut b = Block::sized(w, 46.);
        b.card(rect(0., 0., w, 46.), me);
        b.mark(Shape::Model { look: own.look, at: pt(10., 5.), side: 36. }, me);
        let room = (w - 70.) * 0.48;
        let used = b.text(56., 19., &own.name, room, NAME, me);
        let words: Vec<&str> = [own.made.as_str(), own.address.as_str()]
            .into_iter()
            .chain(own.notes.iter().take(1).map(String::as_str))
            .filter(|t| !t.is_empty())
            .collect();
        b.text(56. + used + 7., 19., &words.join(" \u{b7} "), room - used - 7., QUIET, None);
        let feeds: Vec<String> = battery
            .feeds
            .iter()
            .map(|(g, outlet)| {
                let name = &self.f.gear[*g].name;
                if outlet.is_empty() { name.clone() } else { format!("{outlet} {name}") }
            })
            .collect();
        let feeds =
            if feeds.is_empty() { "nothing is written down as being on it".into() } else { feeds.join(", ") };
        b.text(56., 34., &feeds, room, if battery.feeds.is_empty() { QUIET } else { BODY }, None);
        let words = cut_words(self.f, at);
        let x = 56. + room + 14.;
        let lines = broken(&words, w - x - 12., 3, BODY);
        let y = 23. + 3.5 - (lines.len() as f64 - 1.) * 6.;
        for (n, line) in lines.iter().enumerate() {
            b.text(x, y + n as f64 * 12., line, w - x - 12., BODY, None);
        }
        let say = format!("{}, UPS, {feeds}. {words}", own.name);
        b.spot(rect(0., 0., w, 46.), What::Thing(me.unwrap_or(0)), say);
        b
    }

    // ---- the parts round it -------------------------------------------------------------

    fn head(&self, w: f64, o: &SheetOptions, room: f64) -> Block {
        let f = self.f;
        let document = f.design.document.as_ref();
        let mut b = Block::sized(w, 32.);
        let name = document.map(|d| names::short(&d.project.name, 100)).unwrap_or_default();
        let counts = self.counts();
        let figures: f64 =
            counts.iter().map(|(n, t)| NAME.width(n) + BODY.width(t) + 20.).sum::<f64>().min(w * 0.55);
        let used = b.text(
            0.,
            24.,
            &name,
            w - figures - room - 20.,
            Style { part: super::marks::Part::Plain, ..TITLE },
            None,
        );
        let about = document.map(|d| names::short(d.project.description.trim(), 120)).unwrap_or_default();
        let one = (f.nets.len() == 1).then(|| &f.nets[0]);
        let net = one.map(|n| {
            if n.range.is_empty() || n.range == n.name {
                n.name.clone()
            } else {
                format!("{}, {}", n.name, n.range)
            }
        });
        let net = net.map(|n| format!("one network: {n}")).unwrap_or_default();
        let words: Vec<String> =
            [about, net, super::day(&o.date)].into_iter().filter(|t| !t.is_empty()).collect();
        b.text(used + 14., 24., &words.join(" \u{b7} "), w - used - figures - room - 40., QUIET, None);
        let mut x = w - room;
        for (n, text) in counts.iter().rev() {
            let wide = BODY.width(text);
            b.text_end(x, 24., text, wide + 2., QUIET, None);
            x -= wide + 4.;
            let wide = NAME.width(n);
            b.text_end(x, 24., n, wide + 2., Style { part: super::marks::Part::Plain, ..NAME }, None);
            x -= wide + 14.;
        }
        b
    }

    /// What there is, in figures.
    fn counts(&self) -> Vec<(String, String)> {
        let f = self.f;
        let is_way = |g: usize| f.ways.iter().any(|w| w.chain.first() == Some(&g));
        let machines = (0..f.gear.len()).filter(|g| !is_way(*g)).count();
        let services = f.design.count(|is| *is == Is::Service);
        let people = f.design.heads();
        let mut out = Vec::new();
        let mut add = |n: usize, one: &str, many: &str| {
            if n > 0 {
                out.push((n.to_string(), if n == 1 { one.to_owned() } else { many.to_owned() }));
            }
        };
        let sites: HashSet<&String> =
            f.gear.iter().filter_map(|g| f.sites.get(g.place)).filter(|s| !s.is_empty()).collect();
        if sites.len() > 1 {
            add(sites.len(), "site", "sites");
        }
        add(machines, "device", "devices");
        add(services, "service", "services");
        add(people as usize, "person", "people");
        let fed: HashSet<usize> = f.batteries.iter().flat_map(|b| b.feeds.iter().map(|f| f.0)).collect();
        add(fed.len(), "is on a UPS", "are on a UPS");
        out
    }

    /// The networks, each in its colour.
    fn nets(&self, w: f64) -> Block {
        let f = self.f;
        let count = f.nets.len();
        let mut b = Block::sized(w, 0.);
        if count < 2 {
            return b;
        }
        const APART: f64 = 8.;
        if count > 12 {
            // So many are a list, which is still read at once by its colours.
            const APART: f64 = 24.;
            let columns = (((w + APART) / 262.).floor() as usize).max(1);
            let cw = (w + APART) / columns as f64 - APART;
            for (i, net) in f.nets.iter().enumerate() {
                let (x, y) = ((i % columns) as f64 * (cw + APART), (i / columns) as f64 * 19.);
                b.fill(rect(x, y + 2., 4., 14.), 1., Tone::Net(i), None);
                let range = DIM.width(&net.range).min(cw * 0.45);
                b.text_end(x + cw, y + 12.5, &net.range, range + 2., DIM, None);
                let used = b.text(x + 10., y + 12.5, &net.name, cw - range - 20., plain(NAME), None);
                if net.number != net.name {
                    b.text(x + 16. + used, y + 12.5, &net.number, cw - range - used - 26., DIM, None);
                }
            }
            b.h = count.div_ceil(columns) as f64 * 19.;
            return b;
        }
        let most = ((w + APART) / (176. + APART)).floor().max(1.) as usize;
        let columns = if count <= most { count } else { most.min(count.div_ceil(2).max(2)) };
        let cw = (w + APART) / columns as f64 - APART;
        let notes = f.nets.iter().any(|n| !n.note.is_empty());
        let ranges = f.nets.iter().any(|n| !n.range.is_empty() && n.range != n.name);
        let h = 27. + if ranges { 14. } else { 0. } + if notes { 13. } else { 0. };
        for (i, net) in f.nets.iter().enumerate() {
            let (x, y) = ((i % columns) as f64 * (cw + APART), (i / columns) as f64 * (h + APART));
            b.card(rect(x, y, cw, h), None);
            b.fill(rect(x + 1., y, cw - 2., 4.), 2., Tone::Net(i), None);
            let number = if net.number == net.name { "" } else { &net.number };
            let taken = DIM.width(number) + 8.;
            b.text(x + 10., y + 19., &net.name, cw - 20. - taken, Style { size: 13., ..plain(NAME) }, None);
            b.text_end(x + cw - 10., y + 19., number, taken, DIM, None);
            let mut at = y + 33.;
            if ranges {
                let range = if net.range == net.name { "" } else { &net.range };
                b.text(x + 10., at, range, cw - 20., CODE, None);
                at += 13.;
            }
            b.text(x + 10., at, &net.note, cw - 20., QUIET, None);
        }
        b.h = count.div_ceil(columns) as f64 * (h + APART) - APART;
        b
    }

    /// The way in: each line, and what stands between it and the first gear of one's own. The
    /// last of the first goes across to what is beside it, which is `beside` high.
    fn way_in(&self, w: f64, beside: f64, gap: f64) -> Block {
        let f = self.f;
        let mut b = Block::sized(w, 0.);
        b.eyebrow(0., 9., "From outside", w);
        let mut y = 16.;
        for (n, way) in f.ways.iter().enumerate() {
            let steps = way.chain.len();
            let pitch = if n == 0 && steps > 1 {
                ((beside - 62.) / (steps as f64 - 1.)).clamp(48., 60.)
            } else {
                54.
            };
            for (i, g) in way.chain.iter().enumerate() {
                let own = &f.gear[*g];
                let me = own.thing;
                b.mark(Shape::Model { look: own.look, at: pt(0., y), side: 46. }, me);
                let used = b.text(56., y + 18., &own.name, w - 60., NAME, me);
                let role = if own.role.eq_ignore_ascii_case(&own.name) { "" } else { &own.role };
                let last = i + 1 == steps;
                let room = if last { w - 76. - used } else { w - 62. - used };
                let role = b.text(56. + used + 6., y + 18., role, room, QUIET, None);
                let told: Vec<&str> = [own.made.as_str(), own.address.as_str()]
                    .into_iter()
                    .chain(own.notes.iter().map(String::as_str))
                    .filter(|t| !t.is_empty())
                    .collect();
                b.lines((56., y + 31.), &told.join(" \u{b7} "), w - 56., 2, QUIET, None);
                let say = me.map(|t| self.say_gear(Some(*g), t)).unwrap_or_default();
                b.spot(rect(0., y, w, 46.), What::Thing(me.unwrap_or(0)), say);
                if !last {
                    b.fill(rect(21., y + 46., 4., (pitch - 46.).max(3.)), 0., Tone::Cable, None);
                }
                if last {
                    let straight = n == 0 && y + 14. < beside && way.edges.first() == f.bands.first();
                    if straight {
                        let from = 56. + used + if role > 0. { role + 12. } else { 8. };
                        b.fill(rect(from, y + 12., w + gap - from, 4.), 0., Tone::Cable, None);
                    } else if let Some(edge) = way.edges.first() {
                        let names: Vec<&str> = way.edges.iter().map(|e| f.gear[*e].name.as_str()).collect();
                        let _ = edge;
                        b.text(
                            56.,
                            y + 31. + if told.is_empty() { 0. } else { 24. },
                            &format!("to {}", names.join(", ")),
                            w - 56.,
                            QUIET,
                            None,
                        );
                    }
                }
                y += if last { 60. } else { pitch };
            }
        }
        b.h = y - 6.;
        b
    }

    /// Everything that has an address, from A to Z.
    fn addresses(&self) -> Vec<(String, String, usize)> {
        let f = self.f;
        let mut all: Vec<(String, String, usize)> = Vec::new();
        for own in &f.gear {
            if let Some(thing) = own.thing.filter(|_| !own.address.is_empty()) {
                all.push((own.name.clone(), own.address.clone(), thing));
            }
        }
        for (i, thing) in f.design.things.iter().enumerate() {
            let shown = thing.folded.is_none() && thing.key.service().is_some();
            let inside = f.design.children(i).is_empty() || thing.is == Is::Service;
            if let Some(number) = self.number_of(i).filter(|_| shown && inside) {
                all.push((self.name(i), number, i));
            }
        }
        all.sort_by(|a, b| natural(&a.0, &b.0).then_with(|| a.1.cmp(&b.1)));
        all.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1);
        all
    }

    fn index_lines(&self, b: &mut Block, all: &[(String, String, usize)], x: f64, y: f64, w: f64) {
        for (n, (name, address, thing)) in all.iter().enumerate() {
            let y = y + n as f64 * LINE;
            let taken = CODE.width(address).min(w * 0.62);
            b.text(x, y + 10., name, w - taken - 8., Style { size: 10.4, ..BODY }, Some(*thing));
            b.text_end(x + w, y + 10., address, taken + 2., CODE, None);
            b.line(pt(x, y + 13.6), pt(x + w, y + 13.6), 0.5, Tone::Edge, false, None);
            b.spot(rect(x, y, w, LINE), What::Thing(*thing), format!("{name}, {address}"));
        }
    }

    /// How to read it: only what is on it.
    fn legend(&self, w: f64) -> Block {
        let f = self.f;
        let mut b = Block::sized(w, 0.);
        let mut y = 26.;
        let row = |b: &mut Block, y: &mut f64, text: &str, draw: &dyn Fn(&mut Block, f64)| {
            draw(b, *y - 3.);
            b.text(60., *y, text, w - 60., BODY, None);
            *y += 17.;
        };
        let hung = f.wires.iter().filter(|w| w.ends.iter().any(|(g, _)| self.bands.contains(g)));
        let hung: Vec<_> = hung.collect();
        if f.nets.len() > 1 {
            if let Some(net) = hung.iter().find(|w| w.nets.len() == 1 && !w.air).map(|w| w.nets[0]) {
                row(&mut b, &mut y, "One colour: one network", &|b, y| {
                    b.fill(rect(0., y - 6., 5., 12.), 0., Tone::Net(net), None);
                });
            }
            if let Some(wire) = hung.iter().find(|w| w.nets.len() > 1) {
                let nets: Vec<usize> = wire.nets.iter().take(5).copied().collect();
                row(&mut b, &mut y, "Stripes: several on one cable", &|b, y| {
                    for (n, net) in nets.iter().enumerate() {
                        b.fill(rect(n as f64 * 3., y - 6., 3., 12.), 0., Tone::Net(*net), None);
                    }
                });
            }
        }
        let mut speeds: Vec<&str> =
            hung.iter().filter(|w| !w.air).filter_map(|w| w.speed.as_deref()).collect();
        speeds.sort_by(|a, b| super::read::megabits(a).total_cmp(&super::read::megabits(b)));
        speeds.dedup();
        // One line for each width there is.
        let mut widths: Vec<(f64, &str)> = Vec::new();
        for speed in speeds {
            let wide = width_of(Some(speed));
            if widths.iter().all(|w| w.0 != wide) {
                widths.push((wide, speed));
            }
        }
        if widths.len() > 1 {
            let words: Vec<&str> = widths.iter().map(|w| w.1).collect();
            row(&mut b, &mut y, &format!("How fast: {}", words.join(", ")), &|b, y| {
                let mut x = 0.;
                for (wide, _) in &widths {
                    b.fill(rect(x, y - 6., *wide, 12.), 0., Tone::Cable, None);
                    x += wide + 4.;
                }
            });
        }
        if hung.iter().any(|w| w.air) {
            row(&mut b, &mut y, "Over the air", &|b, y| {
                b.line(pt(2., y - 7.), pt(2., y + 7.), 1.6, Tone::Cable, true, None);
            });
        }
        let ended = (0..f.gear.len()).filter(|g| f.gear[*g].is_big()).find_map(|g| {
            let sections = self.sections(f.gear[g].thing?);
            let section = sections.iter().find(|s| s.right.ends_with(".x"))?;
            let own = section.entries.iter().find(|e| e.end.starts_with('.'))?;
            Some((own.end.clone(), section.right.replace(".x", &own.end)))
        });
        if let Some((end, whole)) = ended {
            row(&mut b, &mut y, &format!("The end of its address, {whole}"), &|b, y| {
                b.text(0., y + 3., &end, 56., CODE, None);
            });
        }
        if y > 26. {
            b.eyebrow(0., 9., "How to read it", w);
            b.h = y - 12.;
        }
        b
    }

    /// What takes the most with it, along the foot.
    fn stops(&self, tolls: &Tolls, w: f64) -> Block {
        let mut b = Block::sized(w, 0.);
        let most = ((w / 210.).floor() as usize).clamp(1, 5);
        let shown: Vec<_> = tolls.all.iter().take(most).collect();
        b.eyebrow(0., 9., "If it stops", w);
        if shown.is_empty() {
            if self.f.gear.len() < 3 {
                return Block::default();
            }
            let words = "Nothing here takes much else with it, as far as is written down.";
            b.text(0., 26., words, w, QUIET, None);
            b.h = 32.;
            return b;
        }
        const APART: f64 = 14.;
        let cw = ((w + APART) / shown.len() as f64 - APART).min(420.);
        for (n, toll) in shown.into_iter().enumerate() {
            let x = n as f64 * (cw + APART);
            let count = toll.count_words();
            let taken = CODE.width(&count) + 8.;
            b.text(x, 26., &self.name(toll.thing), cw - taken, plain(NAME), None);
            b.text_end(x + cw, 26., &count, taken, CODE, None);
            b.fill(rect(x, 31., cw, 3.), 1.5, Tone::Wash, None);
            b.fill(rect(x, 31., (cw * toll.share(tolls)).max(3.), 3.), 1.5, Tone::Bad, None);
            b.lines((x, 46.), &toll.words, cw, 2, QUIET, None);
            let words = format!("If {} stops: {count}. {}", self.name(toll.thing), toll.words);
            b.spots.push(Spot {
                at: rect(x, 14., cw, 46.),
                what: What::Thing(toll.thing),
                asks: true,
                words,
            });
        }
        b.h = 60.;
        b
    }

    /// What nothing joins to the rest, side by side, and counted when there is much of it.
    fn loose(&mut self, all: &[usize], w: f64) -> Block {
        let mut b = Block::sized(w, 0.);
        if all.is_empty() {
            return b;
        }
        let used = b.eyebrow(0., 9., "Not joined to anything here", w);
        b.text(used + 10., 9., "No cable or link of theirs is written down.", w - used - 10., QUIET, None);
        // Those with much in them are drawn as any other machine.
        let (big, small): (Vec<usize>, Vec<usize>) = all.iter().partition(|g| self.f.gear[**g].is_big());
        let mut y = 16.;
        for frame in self.frames(&big, w) {
            for made in self.frame(&frame, w, &big) {
                let h = made.h;
                b.put(made, 0., y);
                y += h + 10.;
            }
        }
        let columns = ((w / 132.).floor() as usize).max(1);
        let mut parts: Vec<Vec<usize>> = Vec::new();
        if small.len() > columns {
            let mut by: Vec<(String, Vec<usize>)> = Vec::new();
            for g in &small {
                let own = &self.f.gear[*g];
                let key = format!("{}/{}", own.kind.as_str(), own.role);
                match by.iter_mut().find(|b| b.0 == key) {
                    Some(b) => b.1.push(*g),
                    None => by.push((key, vec![*g])),
                }
            }
            parts.extend(by.into_iter().map(|b| b.1));
        } else {
            parts.extend(small.iter().map(|g| vec![*g]));
        }
        let cw = if parts.len() > columns {
            w / columns as f64
        } else {
            (w / parts.len().max(1) as f64).min(200.)
        };
        for row in parts.chunks(columns) {
            let mut tall = 0f64;
            let mut made: Vec<Block> = Vec::new();
            for part in row {
                let card = if let [one] = part.as_slice() {
                    self.small(*one, cw - 6.)
                } else {
                    self.counted(part, cw - 6.)
                };
                tall = tall.max(card.h);
                made.push(card);
            }
            for (n, mut card) in made.into_iter().enumerate() {
                if let Some(Shape::Rect { rect, .. }) = card.marks.first_mut().map(|m| &mut m.shape) {
                    rect.height = tall;
                }
                b.put(card, n as f64 * cw, y);
            }
            y += tall + 8.;
        }
        b.h = y - 8.;
        b
    }

    // ---- hosts ----------------------------------------------------------------------------

    /// A host that does nothing but pass the network on to one other, which is drawn right
    /// under it.
    fn trunk(&self, host: usize) -> Option<usize> {
        let own = &self.f.gear[host];
        let [child] = own.down.as_slice() else { return None };
        // Joined to a third as well, it has more to say.
        let plain = self.f.wires.len() > 1 && own.up.is_none() && self.is_band(*child);
        plain.then_some(*child)
    }

    fn trunk_blocks(&mut self, host: usize, child: usize, w: f64, from: Dense) -> Vec<Block> {
        self.led = Some(child);
        let mut below = self.band(child, w, from);
        self.led = None;
        let came = std::mem::take(&mut self.came);
        let mut b = self.lead(host, w);
        let joined: Vec<usize> = self.f.gear[child].up.as_ref().map(|u| u.1.clone()).unwrap_or_default();
        const HIGH: f64 = 28.;
        let mut right = 0f64;
        for (x, wire) in &came {
            if joined.contains(wire) {
                let from = b.h;
                self.cable(&mut b, *x, from, from + HIGH, *wire, 14.);
                right = right.max(*x);
            }
        }
        let words = self.trunk_words(host, &joined);
        let left = came.iter().filter(|c| joined.contains(&c.1)).map(|c| c.0).fold(w, f64::min);
        let y = b.h + 18.;
        // On whichever side there is room for all of it.
        if CODE.width(&words) + right + 40. <= w || left < w / 2. {
            b.text(right + 34., y, &words, w - right - 40., CODE, None);
        } else {
            b.text_end(left - 20., y, &words, left - 30., CODE, None);
        }
        let first = below.remove(0);
        let top = b.h + HIGH;
        b.h = top + first.h;
        b.put(first, 0., top);
        let mut out = vec![b];
        out.append(&mut below);
        out
    }

    fn trunk_words(&self, host: usize, wires: &[usize]) -> String {
        let f = self.f;
        let list =
            |names: Vec<&str>| names.into_iter().filter(|n| !n.is_empty()).collect::<Vec<_>>().join(" and ");
        let ends = |at: usize| -> String {
            let ports = wires.iter().filter_map(|w| {
                let wire = &f.wires[*w];
                let own = if at == 0 { host } else { wire.far(host).0 };
                Some(f.gear[own].ports[wire.near(own)?].name.as_str())
            });
            list(ports.collect())
        };
        let (a, b) = (ends(0), ends(1));
        let mut parts = Vec::new();
        let speed = f.wires[wires[0]].speed.clone().unwrap_or_default();
        let bond = wires.iter().any(|w| f.wires[*w].bond);
        parts.push(match (wires.len(), speed.is_empty()) {
            (1, _) => speed,
            (n, true) => format!("{n} cables"),
            (n, false) => format!("{n} \u{d7} {speed}{}", if bond { " as one" } else { "" }),
        });
        if !a.is_empty() && !b.is_empty() {
            parts.push(format!("{a} to {b}"));
        }
        let nets = f.wires[wires[0]].nets.len();
        if nets > 1 {
            parts.push(if nets == f.nets.len() { "all networks".into() } else { format!("{nets} networks") });
        }
        parts.retain(|p| !p.is_empty());
        parts.join(", ")
    }

    /// A host, or two of which the upper only leads to the lower.
    fn host(&mut self, host: usize, child: Option<usize>, w: f64, from: Dense) -> Vec<Block> {
        match child {
            Some(child) => self.trunk_blocks(host, child, w, from),
            None => self.band(host, w, from),
        }
    }

    /// Whether a host has so little on it that half the width is enough.
    fn is_narrow(&self, host: usize, half: f64, w: f64, from: Dense) -> bool {
        let f = self.f;
        let lower = self.trunk(host).filter(|_| !self.brief).unwrap_or(host);
        let (need, big) = self.need(lower, w, from);
        need <= half - 16.
            && big <= 1
            && [host, lower].iter().all(|h| f.gear[*h].services <= 2)
            && f.gear[lower]
                .down
                .iter()
                .all(|d| self.brief || !f.gear[*d].is_big() || f.gear[*d].services <= 12)
    }

    /// Hosts one under the other, and two beside each other where both are narrow. Each block
    /// says which hosts are on it.
    fn hosts(&mut self, all: &[usize], w: f64, from: Dense, pairs: Pairs) -> Vec<(Vec<usize>, Block)> {
        const APART: f64 = 16.;
        let half = (w - APART) / 2.;
        let mut out: Vec<(Vec<usize>, Block)> = Vec::new();
        let mut left: Vec<Vec<usize>> = Vec::new();
        let mut done: HashSet<usize> = HashSet::new();
        for host in all {
            if done.insert(*host) {
                let child = self.trunk(*host).filter(|c| !self.brief && all.contains(c));
                done.extend(child);
                left.push(std::iter::once(*host).chain(child).collect());
            }
        }
        let mut i = 0;
        while i < left.len() {
            progress::check();
            let one = left[i][0];
            let next = left.get(i + 1).map(|u| u[0]);
            if next.is_some_and(|n| {
                // Only the second gives way. So one thing more on it does not turn them all about.
                let room = if pairs == Pairs::Tight { half } else { w };
                pairs != Pairs::No
                    && self.is_narrow(one, half, w, from)
                    && self.is_narrow(n, half, room, from)
            }) {
                let mut b = Block::sized(w, 0.);
                for (n, unit) in [&left[i], &left[i + 1]].into_iter().enumerate() {
                    let mut y = 0.;
                    for block in self.host(unit[0], unit.get(1).copied(), half, from) {
                        let high = block.h;
                        b.put(block, n as f64 * (half + APART), y);
                        y += high + GAP;
                    }
                    b.h = b.h.max(y - GAP);
                }
                out.push(([left[i].clone(), left[i + 1].clone()].concat(), b));
                i += 2;
                continue;
            }
            for (n, block) in self.host(one, left[i].get(1).copied(), w, from).into_iter().enumerate() {
                out.push((if n == 0 { left[i].clone() } else { Vec::new() }, block));
            }
            i += 1;
        }
        out
    }

    // ---- pages ------------------------------------------------------------------------------

    /// Everything on one page of this size, when it fits.
    fn single(
        &mut self,
        (w, h): (f64, f64),
        o: &SheetOptions,
        tolls: &Tolls,
        (pairs, from): (Pairs, Dense),
    ) -> Option<(Block, bool)> {
        self.groups.clear();
        self.placed.clear();
        self.most = f64::INFINITY;
        let f = self.f;
        let inner = w - 2. * MARGIN;
        let bottom = h - MARGIN - FOOT;
        let mut page = Block::sized(w, h);
        page.put(self.head(inner, o, self.logo_room), MARGIN, MARGIN - 6.);
        let mut y = MARGIN + 32.;
        let nets = self.nets(inner);
        if nets.h > 0. {
            y += nets.h + 14.;
            let h = nets.h;
            page.put(nets, MARGIN, y - h - 14.);
        }
        let all = self.addresses();
        let legend = self.legend(260.);
        let has_left = !f.ways.is_empty() || !all.is_empty();
        let left = if !has_left {
            0.
        } else if w < 1000. {
            236.
        } else {
            266.
        };
        let gap = if has_left { 18. } else { 0. };
        let (x, main) = (MARGIN + left + gap, inner - left - gap);
        let top = y;

        self.used.clear();
        let bands = self.hosts(&f.bands, main, from, pairs);
        let mut blocks: Vec<Block> = bands.into_iter().map(|b| b.1).collect();
        if top + blocks.iter().map(|b| b.h + GAP).sum::<f64>() > bottom + GAP {
            return None;
        }
        let loose = f.loose.clone();
        blocks.push(self.loose(&loose, main));
        blocks.extend(self.outside_blocks(main));
        blocks.extend(self.power(main, |_| true));
        let beside = blocks.first().map_or(0., |b| b.h.min(170.));
        blocks.retain(|b| b.h > 0.);
        let stops = self.stops(tolls, main);
        if stops.h > 0. {
            blocks.push(stops);
        }
        let need: f64 = blocks.iter().map(|b| b.h).sum::<f64>() + GAP * (blocks.len().max(1) - 1) as f64;
        if top + need > bottom {
            return None;
        }
        // A page with a little room to spare lets things breathe.
        let spare = (bottom - top - need).max(0.);
        let extra = (spare / blocks.len().max(1) as f64).min(14.);
        let mut at = top;
        for block in blocks {
            let h = block.h;
            page.put(block, x, at);
            at += h + GAP + extra;
        }
        let mut fits = true;
        if has_left {
            let mut y = top;
            if !f.ways.is_empty() {
                let way = self.way_in(left, beside, gap);
                let h = way.h;
                page.put(way, MARGIN, y - 2.);
                y += h + 10.;
            }
            let read = if legend.h > 0. { legend.h + 22. } else { 0. };
            let room = bottom - y - read - 24.;
            if !all.is_empty() {
                if y > top {
                    page.rule(MARGIN, y - 4., left);
                    y += 8.;
                }
                page.eyebrow(MARGIN, y + 7., "Find an address", left);
                y += 14.;
                fits = all.len() as f64 * LINE <= room;
                if fits {
                    self.index_lines(&mut page, &all, MARGIN, y, left);
                    y += all.len() as f64 * LINE + 12.;
                } else {
                    page.text(MARGIN, y + 10., "All of them, from A to Z, are on page 2.", left, BODY, None);
                    y += 24.;
                }
            }
            if legend.h > 0. {
                if y > top {
                    page.rule(MARGIN, y - 2., left);
                    y += 10.;
                }
                page.put(legend, MARGIN, y);
            }
        }
        Some((page, fits))
    }

    /// What runs on the internet, and what nobody has given a machine.
    fn outside_blocks(&self, w: f64) -> Vec<Block> {
        let away = self.elsewhere(&Key::Internet, w, "Runs on the internet", "");
        let lost =
            self.elsewhere(&Key::Nowhere, w, "On no machine yet", "Nobody has written down where these run.");
        away.into_iter().chain(lost).collect()
    }

    /// Batteries that stand in no frame.
    fn power(&mut self, w: f64, which: impl Fn(&usize) -> bool) -> Vec<Block> {
        let left: Vec<usize> =
            (0..self.f.batteries.len()).filter(|u| !self.placed.contains(u) && which(u)).collect();
        if left.is_empty() {
            return Vec::new();
        }
        let across = if left.len() > 1 && w > 1000. { 2 } else { 1 };
        let each = (w + 10.) / across as f64 - 10.;
        let mut out = Vec::new();
        for (n, row) in left.chunks(across).enumerate() {
            let top = if n == 0 { 14. } else { 0. };
            let mut b = Block::sized(w, 0.);
            if n == 0 {
                b.eyebrow(0., 9., "Power", w);
            }
            for (c, u) in row.iter().enumerate() {
                self.placed.insert(*u);
                let made = self.battery(*u, each);
                b.h = b.h.max(top + made.h);
                b.put(made, c as f64 * (each + 10.), top);
            }
            out.push(b);
        }
        out
    }

    /// A page of addresses, in as many columns as go.
    fn address_pages(&self, (w, h): (f64, f64), o: &SheetOptions) -> Vec<Block> {
        let all = self.addresses();
        let inner = w - 2. * MARGIN;
        let top = MARGIN + 44.;
        let rows = ((h - top - MARGIN - FOOT) / LINE).floor().max(1.) as usize;
        const APART: f64 = 26.;
        let columns = (((inner + APART) / (250. + APART)).floor() as usize).max(1);
        let cw = (inner + APART) / columns as f64 - APART;
        let mut out = Vec::new();
        for page in all.chunks(rows * columns) {
            let mut b = Block::sized(w, h);
            self.page_head(&mut b, "Find an address", inner, o);
            for (c, column) in page.chunks(rows).enumerate() {
                self.index_lines(&mut b, column, MARGIN + c as f64 * (cw + APART), top, cw);
            }
            out.push(b);
        }
        out
    }

    /// The head of every page after the first: where one is, and the colours.
    fn page_head(&self, b: &mut Block, title: &str, w: f64, o: &SheetOptions) {
        let f = self.f;
        let name = f.design.document.as_ref().map(|d| names::short(&d.project.name, 80)).unwrap_or_default();
        let _ = o;
        let used = b.text(MARGIN, MARGIN + 14., title, w * 0.5, Style { size: 18., ..plain(BIG) }, None);
        let used = used + 12. + b.text(MARGIN + used + 12., MARGIN + 14., &name, w * 0.25, QUIET, None);
        // As many of the networks as go there.
        if (2..=12).contains(&f.nets.len()) {
            let wide: f64 = f.nets.iter().map(|n| 14. + BODY.width(&n.name) + 12.).sum();
            if used + wide + 20. < w {
                let mut x = MARGIN + w - wide + 12.;
                for (i, net) in f.nets.iter().enumerate() {
                    b.fill(rect(x, MARGIN + 6., 9., 9.), 1.5, Tone::Net(i), None);
                    x += 14. + b.text(x + 14., MARGIN + 14., &net.name, 200., BODY, None) + 12.;
                }
            }
        }
        b.rule(MARGIN, MARGIN + 24., w);
    }
}

fn plain(s: Style) -> Style {
    Style { part: super::marks::Part::Plain, ..s }
}

/// What goes on the pages after the first, with where it stands and the hosts on it.
struct Stand {
    place: usize,
    block: Block,
    hosts: Vec<usize>,
    /// Its place is named over it. Otherwise each host says where it is.
    named: bool,
}

/// A page while it is filled.
#[derive(Default)]
struct Draft {
    blocks: Vec<(usize, Block, bool)>,
    hosts: Vec<usize>,
    used: f64,
}

/// A line of what is on which page.
#[derive(Clone, PartialEq)]
struct Content {
    title: String,
    words: String,
    page: usize,
}

const TOP: f64 = MARGIN + 38.;
/// Room for the name of a place over what stands there.
const NAMED: f64 = 24.;

impl Lay<'_> {
    /// Everything that the overview does not show whole, a place at a time.
    fn stands(&mut self, w: f64) -> Vec<Stand> {
        let f = self.f;
        // Places in the order in which the way in comes to them, one site after the other.
        let outside: HashSet<usize> = f.ways.iter().flat_map(|w| w.chain.clone()).collect();
        let mut order: Vec<usize> = Vec::new();
        for g in f.bands.iter().copied().chain((0..f.gear.len()).filter(|g| !outside.contains(g))) {
            let place = f.gear[g].place;
            if !order.contains(&place) {
                order.push(place);
            }
        }
        let mut seen: Vec<&String> = Vec::new();
        for site in order.iter().filter_map(|p| f.sites.get(*p)) {
            if !seen.contains(&site) {
                seen.push(site);
            }
        }
        order.sort_by_key(|p| f.sites.get(*p).and_then(|s| seen.iter().position(|o| *o == s)));
        let bands = |place: usize, whole: &HashSet<usize>| -> Vec<usize> {
            let all = f.bands.iter().copied();
            all.filter(|h| f.gear[*h].place == place && !whole.contains(h)).collect()
        };
        // Places with one host and nothing besides stand beside each other, as racks do.
        let light = |place: usize, whole: &HashSet<usize>| {
            bands(place, whole).len() == 1
                && !f.loose.iter().any(|g| f.gear[*g].place == place)
                && !f.batteries.iter().any(|b| f.gear[b.gear].place == place)
        };
        let mut batches: Vec<Vec<usize>> = Vec::new();
        for place in order {
            let site = f.sites.get(place);
            match batches.last_mut() {
                Some(last)
                    if light(place, &self.whole)
                        && last.iter().all(|p| light(*p, &self.whole) && f.sites.get(*p) == site) =>
                {
                    last.push(place);
                }
                _ => batches.push(vec![place]),
            }
        }
        let mut out: Vec<Stand> = Vec::new();
        for batch in batches {
            let place = batch[0];
            let named = batch.len() == 1;
            let here: Vec<usize> = batch.iter().flat_map(|p| bands(*p, &self.whole)).collect();
            for (hosts, block) in self.hosts(&here, w, Dense::Each, Pairs::Whole) {
                let place = hosts.first().map_or(place, |h| f.gear[*h].place);
                // Machines stand in the frame of their place, which has its name.
                let named = named && !hosts.is_empty();
                out.push(Stand { place, block, hosts, named });
            }
            let loose: Vec<usize> = f.loose.iter().copied().filter(|g| f.gear[*g].place == place).collect();
            let block = self.loose(&loose, w);
            out.push(Stand { place, block, hosts: Vec::new(), named });
            let own = |u: &usize| f.gear[f.batteries[*u].gear].place == place;
            for block in self.power(w, own) {
                out.push(Stand { place, block, hosts: Vec::new(), named });
            }
        }
        let last = out.last().map_or(0, |s| s.place);
        let outside = if self.elsewhere_told { Vec::new() } else { self.outside_blocks(w) };
        out.extend(outside.into_iter().map(|block| Stand {
            place: last,
            block,
            hosts: Vec::new(),
            named: false,
        }));
        out.retain(|s| s.block.h > 0.);
        out
    }

    fn drafts(&mut self, w: f64, room: f64, first: usize) -> Vec<Draft> {
        let f = self.f;
        let mut out: Vec<Draft> = Vec::new();
        for stand in self.stands(w) {
            let site = |p: usize| f.sites.get(p).filter(|s| !s.is_empty());
            let last = out.last().and_then(|d| d.blocks.last()).map(|b| b.0);
            let empty = f.places.get(stand.place).is_none_or(|p| p.is_empty());
            let bare = last == Some(stand.place) || !self.places_differ || !stand.named || empty;
            let named = if bare { 0. } else { NAMED };
            let far = last.and_then(site).zip(site(stand.place)).is_some_and(|(a, b)| a != b);
            let need = stand.block.h + named;
            if out.last().is_none_or(|d| far || d.used + need > room) {
                if first + out.len() >= MOST_PAGES {
                    break;
                }
                out.push(Draft::default());
            }
            let Some(page) = out.last_mut() else { break };
            page.used += need + GAP;
            page.hosts.extend(&stand.hosts);
            page.blocks.push((stand.place, stand.block, stand.named));
        }
        out
    }

    fn several(&mut self, (w, h): (f64, f64), o: &SheetOptions, tolls: &Tolls) -> Vec<Block> {
        let f = self.f;
        let inner = w - 2. * MARGIN;
        let room = h - MARGIN - FOOT - TOP;
        self.most = room - NAMED;
        self.whole.clear();
        self.page_of.clear();
        // How long the overview is depends on how many pages follow, and those on what it shows
        // whole. After a turn or two both stay as they are.
        let mut first = 1;
        let mut contents: Vec<Content> = Vec::new();
        let mut out = Vec::new();
        for _ in 0..5 {
            self.groups.clear();
            self.placed.clear();

            let overview = self.overview((w, h), o, tolls, &contents);
            let before = std::mem::take(&mut contents);
            let shown = (first, before.len());
            first = overview.len();
            let drafts = self.drafts(inner, room, first);
            let index = if self.told { Vec::new() } else { self.address_pages((w, h), o) };
            contents = drafts
                .iter()
                .enumerate()
                .map(|(n, d)| Content { title: self.title_of(d), words: self.words_of(d), page: first + n })
                .collect();
            // Several pages of one place are told apart by a number.
            for n in 0..contents.len() {
                let same: Vec<usize> =
                    (0..contents.len()).filter(|i| contents[*i].title == contents[n].title).collect();
                if same.len() > 1 && same[0] == n {
                    for (k, i) in same.iter().enumerate() {
                        contents[*i].title += &format!(", {} of {}", k + 1, same.len());
                    }
                }
            }
            if !index.is_empty() {
                let page = first + drafts.len();
                contents.push(Content {
                    title: "Find an address".into(),
                    words: "Everything that has one, from A to Z".into(),
                    page,
                });
            }
            self.page_of.clear();
            self.page_of.extend(self.whole.iter().map(|h| (*h, 0)));
            for (n, draft) in drafts.iter().enumerate() {
                self.page_of.extend(draft.hosts.iter().map(|h| (*h, first + n)));
            }
            out = overview;
            for (draft, content) in drafts.into_iter().zip(&contents) {
                let mut page = Block::sized(w, h);
                self.page_head(&mut page, &content.title, inner, o);
                let several = draft.blocks.iter().any(|b| b.0 != draft.blocks[0].0);
                let spare = (room - draft.used).max(0.);
                let extra = (spare / draft.blocks.len().max(1) as f64).min(12.);
                let mut y = TOP;
                let mut place = usize::MAX;
                for (own, block, named) in draft.blocks {
                    let name = f.places.get(own).filter(|n| !n.is_empty() && named && self.places_differ);
                    if let Some(name) = name.filter(|_| own != place && several) {
                        page.eyebrow(MARGIN, y + 9., name, inner);
                        y += NAMED;
                    }
                    place = own;
                    let high = block.h;
                    page.put(block, MARGIN, y);
                    y += high + GAP + extra;
                }
                out.push(page);
            }
            out.extend(index);
            if contents == before && shown == (first, contents.len()) {
                break;
            }
        }
        out
    }

    fn title_of(&self, draft: &Draft) -> String {
        let f = self.f;
        let mut there: Vec<&str> = Vec::new();
        let hosts = draft.hosts.iter().map(|h| f.gear[*h].place);
        let blocks = draft.blocks.iter().filter(|b| b.2).map(|b| b.0);
        for place in hosts.chain(blocks).filter_map(|p| f.places.get(p)) {
            if !place.is_empty() && !there.contains(&place.as_str()) {
                there.push(place);
            }
        }
        let name = |g: &usize| f.gear[*g].name.as_str();
        let many = |all: &[&str]| match all {
            [first, .., last] if all.len() > 3 => format!("{first} to {last}"),
            [some @ .., last] if !some.is_empty() => format!("{} and {last}", some.join(", ")),
            _ => all.join(""),
        };
        if self.places_differ && !there.is_empty() {
            // On several pages of one place, the hosts tell them apart.
            return many(&there);
        }
        if draft.hosts.is_empty() {
            // By the machines that are on it, where there are any.
            let things = draft.blocks.iter().flat_map(|b| &b.1.spots).filter_map(|s| match s.what {
                What::Thing(t) => f.at(f.design.things[t].key.device()?).filter(|g| f.gear[*g].is_big()),
                _ => None,
            });
            let mut big: Vec<usize> = Vec::new();
            things.for_each(|g| {
                if !big.contains(&g) {
                    big.push(g)
                }
            });
            let named = many(&big.iter().map(name).collect::<Vec<_>>());
            return if named.is_empty() { "The rest of it".to_owned() } else { named };
        }
        many(&draft.hosts.iter().map(name).collect::<Vec<_>>())
    }

    /// What there is on a page, counted.
    fn words_of(&self, draft: &Draft) -> String {
        let mut all: Vec<usize> = Vec::new();
        for block in &draft.blocks {
            for spot in &block.1.spots {
                match spot.what {
                    What::Thing(t) => all.push(t),
                    What::Group(g) => all.extend(self.groups.get(g).into_iter().flatten()),
                    What::Page(_) => {}
                }
            }
        }
        all.sort_unstable();
        all.dedup();
        let gear = all.iter().filter_map(|t| self.f.at(self.f.design.things[*t].key.device()?));
        let services = all.iter().filter(|t| self.f.design.things[**t].is == Is::Service).count();
        let kinds = self.f.kinds(gear);
        let services = if services > 0 { names::plural(services, "service") } else { String::new() };
        [services, kinds].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", ")
    }

    /// The whole design on one page, or a few: its networks, how it hangs together, what is on
    /// which page, and what takes the most with it.
    fn overview(
        &mut self,
        (w, h): (f64, f64),
        o: &SheetOptions,
        tolls: &Tolls,
        contents: &[Content],
    ) -> Vec<Block> {
        let f = self.f;
        let inner = w - 2. * MARGIN;
        let bottom = h - MARGIN - FOOT;
        let mut page = Block::sized(w, h);
        page.put(self.head(inner, o, self.logo_room), MARGIN, MARGIN - 6.);
        let mut y = MARGIN + 32.;
        let nets = self.nets(inner);
        if nets.h > 0. {
            let high = nets.h;
            page.put(nets, MARGIN, y);
            y += high + 14.;
        }
        let left = if f.ways.is_empty() { 0. } else { 266. };
        let gap = if left > 0. { 18. } else { 0. };
        let (x, main) = (MARGIN + left + gap, inner - left - gap);
        // The backbone: whatever leads to something that leads on, and every beginning.
        let spine: Vec<usize> = f
            .bands
            .iter()
            .copied()
            .filter(|b| f.gear[*b].down.iter().any(|d| self.is_band(*d)) || f.gear[*b].up.is_none())
            .collect();
        let columns = ((inner + 10.) / 230.).floor().max(1.) as usize;
        let list = 16. + contents.len().div_ceil(columns) as f64 * 54.;
        // What is on which page has its place under the backbone, as long as there is not too
        // much of it.
        let foot = 74. + list.min((bottom - y) * 0.4);
        self.brief = true;
        let mut made = Vec::new();
        for (from, pairs) in [
            (Dense::Each, Pairs::No),
            (Dense::Each, Pairs::Whole),
            (Dense::Kind, Pairs::Whole),
            (Dense::Counted, Pairs::Whole),
        ] {
            self.whole.clear();
            self.groups.clear();
            made = self.hosts(&spine, main, from, pairs);
            if y + made.iter().map(|b| b.1.h + GAP).sum::<f64>() + foot <= bottom {
                break;
            }
        }
        self.brief = false;
        let beside = made.first().map_or(0., |b| b.1.h.min(170.));
        let top = y;
        let mut left_end = top;
        if left > 0. {
            let way = self.way_in(left, beside, gap);
            left_end = top + way.h + 12.;
            page.put(way, MARGIN, top - 2.);
            let legend = self.legend(left);
            if legend.h > 0. && left_end + legend.h < bottom {
                let high = legend.h;
                page.rule(MARGIN, left_end - 4., left);
                page.put(legend, MARGIN, left_end + 8.);
                left_end += high + 20.;
            }
        }
        // A list of addresses that is short goes here as well.
        let all = self.addresses();
        let need = all.len() as f64 * LINE + 30.;
        self.told = !all.is_empty() && left > 0. && left_end + need <= bottom - 60. && all.len() <= 48;
        if self.told {
            page.rule(MARGIN, left_end - 4., left);
            page.eyebrow(MARGIN, left_end + 13., "Find an address", left);
            self.index_lines(&mut page, &all, MARGIN, left_end + 20., left);
            left_end += need;
        }
        for (hosts, block) in made {
            if y + block.h + foot > bottom && y > top {
                // Told on its own page only.
                for host in &hosts {
                    self.whole.remove(host);
                }
                continue;
            }
            let high = block.h;
            page.put(block, x, y);
            y += high + GAP;
        }
        // What runs elsewhere goes here too, where there is room for it.
        let outside = self.outside_blocks(main);
        let need: f64 = outside.iter().map(|b| b.h + GAP).sum();
        self.elsewhere_told = y + need + foot <= bottom;
        for block in outside.into_iter().filter(|_| self.elsewhere_told) {
            let high = block.h;
            page.put(block, x, y);
            y += high + GAP;
        }
        let mut pages = vec![page];
        let mut y = y.max(left_end) + 6.;
        if !contents.is_empty() {
            let cw = (inner + 10.) / columns as f64 - 10.;
            if let Some(page) = pages.last_mut() {
                page.eyebrow(MARGIN, y + 9., "What is on which page", inner);
            }
            y += 16.;
            for row in contents.chunks(columns) {
                if y + 48. > bottom {
                    let mut next = Block::sized(w, h);
                    self.page_head(&mut next, "What is on which page", inner, o);
                    pages.push(next);
                    y = TOP;
                }
                let Some(page) = pages.last_mut() else { break };
                for (c, own) in row.iter().enumerate() {
                    let x = MARGIN + c as f64 * (cw + 10.);
                    page.card(rect(x, y, cw, 46.), None);
                    let number = format!("page {}", own.page + 1);
                    let taken = DIM.width(&number) + 8.;
                    page.text(x + 9., y + 16., &own.title, cw - 18. - taken, plain(NAME), None);
                    page.text_end(x + cw - 9., y + 16., &number, taken, DIM, None);
                    page.lines((x + 9., y + 29.), &own.words, cw - 18., 2, QUIET, None);
                    let say = format!("{}, {}, {number}", own.title, own.words);
                    page.spot(rect(x, y, cw, 46.), What::Page(own.page), say);
                }
                y += 54.;
            }
            y += 6.;
        }
        let stops = self.stops(tolls, inner);
        if stops.h > 0. {
            if y + stops.h > bottom {
                let mut next = Block::sized(w, h);
                self.page_head(&mut next, "If it stops", inner, o);
                pages.push(next);
                y = TOP;
            }
            if let Some(page) = pages.last_mut() {
                page.put(stops, MARGIN, y);
            }
        }
        pages
    }
}

/// Lays the whole Sheet out on paper of this size.
pub fn lay(f: &Facts, paper: (f64, f64), o: &SheetOptions, tolls: &Tolls, logo: f64) -> Sheet {
    let mut lay = Lay { logo_room: logo, ..Lay::new(f) };
    let mut found: Option<(Block, bool, f64)> = None;
    if f.gear.len() < 400 {
        let at = |lay: &mut Lay, scale: f64, way: (Pairs, Dense)| {
            let made = lay.single((paper.0 / scale, paper.1 / scale), o, tolls, way);
            made.map(|(block, fits)| (block, fits, scale))
        };
        // With all that is known of each service, or with a line for it, before there is more
        // than one page.
        let mut way = (Pairs::No, Dense::Each);
        for (tight, pairs, from) in [
            (false, Pairs::No, Dense::Each),
            (false, Pairs::Whole, Dense::Each),
            (false, Pairs::Tight, Dense::Each),
            (true, Pairs::Tight, Dense::Each),
            (true, Pairs::Tight, Dense::Kind),
        ] {
            (lay.tight, way) = (tight, (pairs, from));
            found = at(&mut lay, 1., way);
            if found.is_some() {
                break;
            }
        }
        if let Some((_, whole, _)) = found {
            // As large as it goes with as much on it as in the least type.
            let least = lay.used.clone();
            let full = !lay.tight && way.0 != Pairs::Tight;
            let ways = if full { vec![(Pairs::No, way.1), (Pairs::Whole, way.1)] } else { vec![] };
            let larger = SCALES[..SCALES.len() - 1].iter().find_map(|scale| {
                ways.iter().find_map(|way| {
                    let made = at(&mut lay, *scale, *way).filter(|made| made.1 || !whole)?;
                    let same = lay.used.iter().all(|(h, d)| least.get(h).is_none_or(|l| d <= l));
                    same.then_some(made)
                })
            });
            // The last that was tried is the one whose groups are kept.
            found = larger.or_else(|| at(&mut lay, 1., way));
        }
    }
    let mut pages: Vec<(Block, f64)> = Vec::new();
    match found {
        Some((block, fits, scale)) => {
            pages.push((block, scale));
            if !fits {
                pages.extend(lay.address_pages(paper, o).into_iter().map(|block| (block, 1.)));
            }
        }
        None => {
            lay.tight = false;
            pages.extend(lay.several(paper, o, tolls).into_iter().map(|block| (block, 1.)));
        }
    }
    let count = pages.len();
    let who: Vec<String> =
        [super::day(&o.date), names::short(&o.author, 80)].into_iter().filter(|t| !t.is_empty()).collect();
    let made = pages
        .into_iter()
        .enumerate()
        .map(|(n, (mut page, scale))| {
            let (w, h) = (page.w, page.h);
            let used = page.marks.iter().map(|m| m.shape.bottom()).fold(0., f64::max);
            let y = h - MARGIN + 8.;
            page.text(MARGIN, y, &format!("NexMap \u{b7} {}", who.join(" \u{b7} ")), w * 0.6, SMALL, None);
            if count > 1 {
                page.text_end(w - MARGIN, y, &format!("Page {} of {count}", n + 1), 120., SMALL, None);
            }
            super::PageOf { marks: page.marks, spots: page.spots, scale, used: used * scale }
        })
        .collect();
    Sheet { pages: made, groups: lay.groups, size: paper }
}
