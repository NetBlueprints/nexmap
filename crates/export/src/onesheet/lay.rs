//! Puts the parts of the Sheet on pages. A small design fills its one page with large type. One
//! that does not fit is told as a whole first, and then a place at a time. Type never gets
//! smaller to make room.

use std::collections::{HashMap, HashSet};

use nexmap_model::Id;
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
const SCALES: [f64; 14] = [3.2, 2.9, 2.6, 2.4, 2.2, 2., 1.85, 1.7, 1.55, 1.42, 1.3, 1.2, 1.1, 1.];
/// Pages of one design. Past that, more of them help nobody.
const MOST_PAGES: usize = 160;
const LINE: f64 = 13.8;

const TITLE: Style = Style { size: 25., ..BIG };

pub struct Lay<'a> {
    pub f: &'a Facts,
    pub groups: Vec<Vec<usize>>,
    /// Services take a line each.
    pub tight: bool,
    /// Each says one thing beside its name, and not two.
    pub short: bool,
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
    /// What to do when something goes wrong has a place of its own on this page.
    help_told: bool,
    /// It goes across the page, over everything else.
    help_wide: bool,
    /// The page with the overview, which is the first unless that is full of what to do.
    pub over: usize,
    bands: HashSet<usize>,
    /// Hosts may take several rows, so that more of what hangs there is told one by one.
    pub spread: bool,
    /// What is counted together is named one by one, with its address.
    pub roomy: bool,
    /// Services that let others in from outside.
    pub doors: HashSet<usize>,
    /// Batteries that stand in a frame already.
    pub placed: HashSet<usize>,
    /// Kept free at the top right of the first page.
    logo_room: f64,
    /// How much of the page that was made last is used, from the top.
    filled: f64,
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

/// What is off before anything stops and what is only planned, under all that stops.
fn beside_it(b: &mut Block, tolls: &Tolls) {
    for words in [&tolls.off, &tolls.planned, &tolls.granted].into_iter().flatten() {
        let high = b.lines((0., b.h + 14.), words, b.w, 3, BODY, None);
        b.h += high + 6.;
    }
}

/// One line of what stops, along the foot.
struct Foot {
    name: String,
    count: String,
    share: f64,
    words: String,
    /// Over how many lines the words go at most.
    lines: usize,
    what: What,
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
            short: false,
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
            help_told: false,
            help_wide: false,
            over: 0,
            bands: f.bands.iter().copied().collect(),
            doors: doors(f),
            spread: false,
            roomy: false,
            placed: HashSet::new(),
            logo_room: 0.,
            filled: 0.,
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
            // Two or three are tried every way, as what one gives up another may use better.
            if (2..=3).contains(&row.len()) {
                let all: Vec<Vec<f64>> =
                    (0..row.len()).map(|i| (1..=7).map(|c| height(i, c)).collect()).collect();
                let mut best = (heights.iter().copied().fold(0., f64::max), columns.iter().sum::<usize>());
                for n in 0..7usize.pow(row.len() as u32) {
                    let own: Vec<usize> = (0..row.len()).map(|i| n / 7usize.pow(i as u32) % 7 + 1).collect();
                    let tall = own.iter().zip(&all).map(|(c, h)| h[c - 1]).fold(0., f64::max);
                    let many = own.iter().sum::<usize>();
                    // Only for a card that is clearly lower, or as low with less.
                    if wide(&own) <= room && (tall < best.0 - 14. || tall <= best.0 && many < best.1) {
                        (best, columns) = ((tall, many), own);
                    }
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

    /// Draws a row of machines. Those the cables do not reach say what they hang on. The first
    /// block may have to be lower than the others.
    pub fn frame(&mut self, frame: &Frame, w: f64, straight: &[usize], first: f64) -> Vec<Block> {
        let mut parts: Vec<Vec<Block>> = Vec::new();
        for (g, from, to) in &frame.cards {
            let thing = self.f.gear[*g].thing.unwrap_or(0);
            parts.push(self.machine(Some(*g), thing, to - from, (first - 60., self.most - 60.)));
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
        let mut b = Block::sized(w, 0.);
        b.card(rect(0., 0., w, 0.), me);
        b.mark(Shape::Model { look: own.look, at: pt(10., 5.), side: 36. }, me);
        let room = (w - 70.) * 0.48;
        let used = b.text(56., 19., &own.name, room, NAME, me);
        let words: Vec<&str> = [own.made.as_str(), own.address.as_str()]
            .into_iter()
            .chain(self.notes(battery.gear).take(1))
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
        let style = if battery.feeds.is_empty() { QUIET } else { BODY };
        let under = b.lines((56., 34.), &feeds, room, 6, style, None);
        let words = cut_words(self.f, at);
        let x = 56. + room + 14.;
        // What a power cut does is said to the end.
        let lines = broken(&words, w - x - 12., 12, BODY);
        b.h = f64::max(34. + under, lines.len() as f64 * 12. + 10.).max(46.);
        if let Some(Shape::Rect { rect, .. }) = b.marks.first_mut().map(|m| &mut m.shape) {
            rect.height = b.h;
        }
        let y = b.h / 2. + 3.5 - (lines.len() as f64 - 1.) * 6.;
        for (n, line) in lines.iter().enumerate() {
            b.text(x, y + n as f64 * 12., line, w - x - 12., BODY, None);
        }
        let say = format!("{}, UPS, {feeds}. {words}", own.name);
        b.spot(rect(0., 0., w, b.h), What::Thing(me.unwrap_or(0)), say);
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
    pub fn counts(&self) -> Vec<(String, String)> {
        let f = self.f;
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
            add(sites.len(), f.site_word, &format!("{}s", f.site_word));
        }
        add(f.devices, "device", "devices");
        add(services, "service", "services");
        let open = (0..f.design.things.len()).filter(|t| self.is_open(*t) == Some(true)).count();
        add(open, "open to the internet", "open to the internet");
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
        let rules = f.nets.iter().any(|n| n.may.is_some());
        // Where the networks say what they may reach, their notes mostly say it again.
        let notes = !rules && f.nets.iter().any(|n| !n.note.is_empty());
        let ranges = f.nets.iter().any(|n| !n.range.is_empty() && n.range != n.name);
        let h =
            27. + if ranges { 14. } else { 0. } + if notes { 13. } else { 0. } + if rules { 31. } else { 0. };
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
            if notes {
                b.text(x + 10., at, &net.note, cw - 20., QUIET, None);
            }
            if rules {
                at += 2.;
                let none = "nobody";
                self.names_beside(&mut b, "may reach", &net.may, "nothing", (x + 10., at, cw - 20.));
                self.names_beside(&mut b, "let in", &net.let_in, none, (x + 10., at + 15., cw - 20.));
            }
        }
        b.h = count.div_ceil(columns) as f64 * (h + APART) - APART;
        b
    }

    /// What a network may reach, each name on a ground of its own, as many as go.
    fn names_beside(
        &self,
        b: &mut Block,
        title: &str,
        names: &Option<Vec<String>>,
        none: &str,
        (x, y, w): (f64, f64, f64),
    ) {
        b.text(x, y, title, 54., QUIET, None);
        let end = x + w;
        let mut x = x + 54.;
        let Some(names) = names else {
            b.text(x, y, "not written down", end - x, QUIET, None);
            return;
        };
        if names.is_empty() {
            b.text(x + 3., y, none, end - x, BODY, None);
        }
        for (n, name) in names.iter().enumerate() {
            let wide = BODY.width(name) + 8.;
            let left = names.len() - n;
            let after = if left > 1 { 22. } else { 0. };
            if x + wide + after > end && n > 0 {
                b.text(x, y, &format!("+{left}"), 22., QUIET, None);
                break;
            }
            let wide = wide.min(end - x - after);
            b.fill(rect(x, y - 9.5, wide, 12.5), 3., Tone::Wash, None);
            b.text(x + 4., y, name, wide - 6., BODY, None);
            x += wide + 4.;
        }
    }

    /// What somebody outside can reach, where anybody has said so.
    fn outsiders(&self, w: f64) -> Block {
        let f = self.f;
        let design = &f.design;
        let mut b = Block::sized(w, 0.);
        let all: Vec<usize> = (0..design.things.len())
            .filter(|t| design.things[*t].is == Is::Service && design.things[*t].folded.is_none())
            .collect();
        let of = |open: Option<bool>| all.iter().copied().filter(move |t| self.is_open(*t) == open);
        let open: Vec<usize> = of(Some(true)).collect();
        let inside = of(Some(false)).count();
        if open.is_empty() && inside == 0 {
            return b;
        }
        b.eyebrow(0., 9., "What outsiders can reach", w);
        let mut y = 26.;
        // Those that let others in, with what is behind each.
        let mut doors: Vec<(usize, Vec<usize>)> = Vec::new();
        let mut alone: Vec<usize> = Vec::new();
        for t in &open {
            match self.door_of(*t) {
                Some(door) => match doors.iter_mut().find(|d| d.0 == door) {
                    Some(d) => d.1.push(*t),
                    None => doors.push((door, vec![*t])),
                },
                None => alone.push(*t),
            }
        }
        let named = |t: usize| {
            let on = design.above(t).first().map(|h| names::short(&design.things[*h].name, 40));
            let ports = self.ports_of(t);
            let begin = if ports.is_empty() { String::new() } else { format!("{ports} to ") };
            format!("{begin}{}{}", self.name(t), on.map(|o| format!(", {o}")).unwrap_or_default())
        };
        for (door, behind) in doors.iter().take(3) {
            y += b.lines((0., y), &named(*door), w, 2, NAME, Some(*door)) - 0.5;
            let count = behind.iter().filter(|t| *t != door).count();
            if count > 0 {
                let words = format!("and from there {} marked", names::plural(count, "service"));
                let used = b.text(0., y, &words, w - 40., QUIET, None);
                super::machine::chip(&mut b, used + 5., y, true);
                y += 13.5;
            }
        }
        // A door is told with what is behind it.
        alone.retain(|t| doors.iter().all(|d| d.0 != *t));
        for t in alone.iter().take(4) {
            y += b.lines((0., y), &named(*t), w, 2, NAME, Some(*t)) - 0.5;
        }
        let more = doors.len().saturating_sub(3) + alone.len().saturating_sub(4);
        if more > 0 {
            b.text(0., y, &format!("and {more} more"), w, QUIET, None);
            y += 13.;
        }
        if open.is_empty() {
            b.text(0., y, "Nothing, as far as is written down.", w, BODY, None);
            y += 13.;
        }
        if inside > 0 {
            let used = b.text(0., y, "Marked", w, QUIET, None);
            super::machine::chip(&mut b, used + 5., y, false);
            let used = used + 5. + super::machine::chip_width("inside") + 5.;
            b.text(used, y, "only from inside", w - used, QUIET, None);
            y += 13.;
        }
        let doors: Vec<usize> = doors.iter().map(|d| d.0).collect();
        let left = of(None).filter(|t| !doors.contains(t)).count();
        if left > 0 {
            b.text(
                0.,
                y,
                &format!("Of {} it is not written down.", names::plural_as(left, "other", "others")),
                w,
                QUIET,
                None,
            );
            y += 13.;
        }
        b.h = y - 6.;
        b
    }

    /// The service that lets others in to this one.
    pub fn door_of(&self, thing: usize) -> Option<usize> {
        let design = &self.f.design;
        let services = &design.document.as_ref()?.services;
        let own = services.get(design.things[thing].key.service()?.as_str())?;
        design.at(&Key::Service(own.through_id.clone()?))
    }

    /// "443/tcp", or "443" where nobody has said which of the two.
    pub fn ports_of(&self, thing: usize) -> String {
        let design = &self.f.design;
        let document = design.document.as_ref();
        let own = document.and_then(|d| d.services.get(design.things[thing].key.service()?.as_str()));
        let one = |p: &nexmap_model::ServicePort| {
            let protocol = p.protocol.as_ref().map(|p| format!("/{}", names::short(p.as_str(), 8)));
            Some(format!("{}{}", p.port?, protocol.unwrap_or_default()))
        };
        let all: Vec<String> = own.iter().flat_map(|s| &s.ports).filter_map(one).take(3).collect();
        all.join(", ")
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
                // "Internet, an internet provider" says it twice.
                let said = own.name.to_lowercase().contains("internet")
                    && own.role.to_lowercase().contains("internet");
                let role = if said { "" } else { &own.role };
                let last = i + 1 == steps;
                let room = if last { w - 76. - used } else { w - 62. - used };
                let role = b.text(56. + used + 6., y + 18., role, room, QUIET, None);
                let speed = if i == 0 { way.speed.as_str() } else { "" };
                let told: Vec<&str> = [own.made.as_str(), own.address.as_str(), speed]
                    .into_iter()
                    .chain(self.notes(*g))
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

    /// The pages on which services stand without what they need, for lack of room. Where there are
    /// several pages, one of the others may have it.
    fn without_needs(&self, pages: &[(Block, f64)]) -> HashSet<usize> {
        let things = 0..self.f.design.things.len();
        let mut open: HashSet<usize> = things.filter(|t| !self.needs(*t).is_empty()).collect();
        for mark in pages.iter().flat_map(|p| &p.0.marks) {
            if let (Some(owner), Shape::Text { text, .. }) = (mark.owner, &mark.shape)
                && text.starts_with(NEEDS.trim_end())
            {
                open.remove(&owner);
            }
        }
        // What is only counted is nowhere by its name.
        let is_on = |page: &Block| page.marks.iter().any(|m| m.owner.is_some_and(|o| open.contains(&o)));
        let on = pages.iter().enumerate().filter(|(_, p)| is_on(&p.0)).map(|(n, _)| n);
        let on: HashSet<usize> = on.collect();
        if on.is_empty() && !open.is_empty() { HashSet::from([0]) } else { on }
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
            row(&mut b, &mut y, &format!("Thicker is faster: {}", words.join(", ")), &|b, y| {
                let mut x = 0.;
                for (wide, _) in &widths {
                    b.fill(rect(x, y - 6., *wide, 12.), 0., Tone::Cable, None);
                    x += wide + 4.;
                }
            });
        }
        if hung.iter().any(|w| w.air) {
            row(&mut b, &mut y, "Dashes: over the air", &|b, y| {
                b.line(pt(2., y - 7.), pt(2., y + 7.), 1.6, Tone::Cable, true, None);
            });
        }
        if (0..f.design.things.len()).any(|t| self.is_open(t) == Some(true)) {
            row(&mut b, &mut y, "Reached from the internet", &|b, y| {
                super::machine::chip(b, 0., y + 3., true)
            });
        }
        if (0..f.design.things.len()).any(|t| self.is_open(t) == Some(false)) {
            row(&mut b, &mut y, "Only from inside", &|b, y| super::machine::chip(b, 0., y + 3., false));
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

    /// What takes the most with it, along the foot. Where no single thing takes much, what
    /// fails together: a pair, a rack, a feed.
    fn stops(&mut self, tolls: &Tolls, w: f64) -> Block {
        let mut b = Block::sized(w, 0.);
        let most = ((w / 210.).floor() as usize).clamp(1, 5);
        let single = tolls.all.iter().take(most).map(|toll| Foot {
            name: self.name(toll.thing),
            count: toll.count_words(),
            share: toll.share(tolls),
            words: toll.words.clone(),
            lines: if toll.open > 0 { 8 } else { 2 },
            what: What::Thing(toll.thing),
        });
        let mut shown: Vec<Foot> = single.collect();
        for wide in tolls.wide.iter().take(most - shown.len()) {
            // One that gives its name to all that hangs on it is asked about by itself.
            let what = match wide.things[..] {
                [thing] if self.name(thing) == wide.name => What::Thing(thing),
                _ => What::Group(self.group(wide.things.clone())),
            };
            shown.push(Foot {
                name: wide.name.clone(),
                count: wide.count_words(),
                share: tolls.share_of(wide),
                words: wide.words.clone(),
                // Why something is not known is at the end, and goes on it.
                lines: if wide.open > 0 { 8 } else { 2 },
                what,
            });
        }
        let used = b.eyebrow(0., 9., "If it stops", w);
        if shown.is_empty() {
            if self.f.gear.len() < 3 {
                return Block::default();
            }
            let words = "Nothing here takes much else with it, as far as is written down.";
            b.text(0., 26., words, w, QUIET, None);
            b.h = 32.;
            beside_it(&mut b, tolls);
            return b;
        }
        if let Some(words) = tolls.alone_words() {
            b.text(used + 10., 9., &words, w - used - 10., BODY, None);
        }
        if let Some(why) = &tolls.missing
            && !tolls.all.is_empty()
        {
            b.text(used + 10., 9., &format!("At least that. {why}"), w - used - 10., BODY, None);
        } else if let Some(words) = tolls.most_words(shown.len()) {
            b.text(used + 10., 9., &words, w - used - 10., QUIET, None);
        }
        const APART: f64 = 14.;
        let cw = ((w + APART) / shown.len() as f64 - APART).min(420.);
        // Where a number has no room beside its name, all of them have a line of their own. What is not
        // known is part of it.
        let is_wide = |foot: &Foot| CODE.width(&foot.count) > cw * 0.6;
        let own_line = shown.iter().any(is_wide);
        let down = if own_line { 15. } else { 0. };
        let mut more = 0f64;
        for (n, foot) in shown.into_iter().enumerate() {
            let x = n as f64 * (cw + APART);
            if own_line {
                b.text(x, 26., &foot.name, cw, plain(NAME), None);
                b.text(x, 26. + down, &foot.count, cw, CODE, None);
            } else {
                let taken = CODE.width(&foot.count) + 8.;
                b.text(x, 26., &foot.name, cw - taken, plain(NAME), None);
                b.text_end(x + cw, 26., &foot.count, taken, CODE, None);
            }
            b.fill(rect(x, 31. + down, cw, 3.), 1.5, Tone::Wash, None);
            if foot.share > 0. {
                b.fill(rect(x, 31. + down, (cw * foot.share).max(3.), 3.), 1.5, Tone::Bad, None);
            }
            let h = b.lines((x, 46. + down), &foot.words, cw, foot.lines, QUIET, None);
            let own = (h - 2. * QUIET.step()).max(0.);
            more = more.max(own);
            let words = format!("If {} stops: {}. {}", foot.name, foot.count, foot.words);
            b.spots.push(Spot { at: rect(x, 14., cw, 46. + down + own), what: foot.what, asks: true, words });
        }
        b.h = 60. + down + more;
        beside_it(&mut b, tolls);
        b
    }

    /// What nothing joins to the rest, side by side, and counted when there is much of it.
    fn loose(&mut self, all: &[usize], w: f64) -> Block {
        let mut b = Block::sized(w, 0.);
        if all.is_empty() {
            return b;
        }
        let used = b.eyebrow(0., 9., "Not joined to anything here", w);
        let is_open = all.iter().any(|g| self.f.gear[*g].ports.iter().any(|p| p.open.is_some()));
        let words = match is_open {
            true => "What is at the other end is not written down.",
            false => "No cable or link of theirs is written down.",
        };
        b.text(used + 10., 9., words, w - used - 10., QUIET, None);
        // Those with much in them are drawn as any other machine.
        let (big, small): (Vec<usize>, Vec<usize>) = all.iter().partition(|g| self.f.gear[**g].is_big());
        let mut y = 16.;
        for frame in self.frames(&big, w) {
            for made in self.frame(&frame, w, &big, self.most) {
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
        self.help_told = !self.what_to_do().1.is_empty();
        if self.help_wide {
            let (made, rest) = self.help_across(0, (inner, bottom - y), 1);
            if !self.help_told || rest.is_some() {
                return None;
            }
            let high = made.h;
            page.put(made, MARGIN, y);
            y += high + 10.;
        }
        let all = self.addresses();
        let legend = self.legend(260.);
        let has_left = !f.ways.is_empty() || !all.is_empty() || self.help_told && !self.help_wide;
        let left = if !has_left {
            0.
        } else if w < 700. {
            // In the largest type every bit of width counts.
            196.
        } else if w < 1000. {
            236.
        } else {
            266.
        };
        let outsiders = self.outsiders(left);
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
        self.filled = (top + need) / bottom;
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
            if outsiders.h > 0. {
                if y > top {
                    page.rule(MARGIN, y - 4., left);
                    y += 8.;
                }
                let h = outsiders.h;
                page.put(outsiders, MARGIN, y - 2.);
                y += h + 10.;
            }
            let mut help = self.help(left);
            // What somebody has written for a bad day comes before any list.
            if self.help_told && !self.help_wide {
                if y > top {
                    page.rule(MARGIN, y - 4., left);
                    y += 8.;
                }
                let written = std::mem::replace(&mut help, Block::sized(left, 0.));
                let h = written.h;
                page.put(written, MARGIN, y);
                y += h + 10.;
                // However long it is, there is room for where the addresses are and how to read it.
                let least =
                    if all.is_empty() { 0. } else { 46. } + if legend.h > 0. { legend.h + 10. } else { 0. };
                if y + least > bottom {
                    return None;
                }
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
                let h = legend.h;
                page.put(legend, MARGIN, y);
                y += h + 8.;
            }
            // The empty lines: where there is room to spare, and never at the cost of anything else.
            if help.h > 0. && !self.help_told && y + help.h + 16. < bottom {
                if y > top {
                    page.rule(MARGIN, y - 2., left);
                    y += 10.;
                }
                page.put(help, MARGIN, y);
            }
        }
        Some((page, fits))
    }

    /// The notes of a thing, without what stands under "If something goes wrong".
    pub(super) fn notes(&self, gear: usize) -> impl Iterator<Item = &'a str> + use<'a> {
        let own = &self.f.gear[gear];
        let is_told = self.help_told && self.what_to_do().1.iter().any(|(g, _)| *g == gear);
        let before = own.help.as_ref().filter(|_| is_told).map_or(usize::MAX, |h| h.0);
        own.notes.iter().take(before).map(String::as_str)
    }

    /// The things whose notes say what to do, the way in first, and what they say.
    fn what_to_do(&self) -> (Option<usize>, Vec<(usize, &'a str)>) {
        what_to_do(self.f)
    }

    /// What somebody has written for a bad day, in lines as wide as this. All of it: whoever
    /// stands before it then has nothing else.
    fn help_lines(&self, w: f64) -> Vec<String> {
        let said = self.what_to_do().1;
        let mut out = Vec::new();
        for (g, words) in &said {
            let words = words.strip_prefix(IF_WRONG).map_or(*words, str::trim);
            let words = match said.len() {
                1 => words.to_owned(),
                _ => format!("{}: {words}", self.f.gear[*g].name),
            };
            out.extend(words.lines().flat_map(|line| broken(line, w, usize::MAX, BODY)));
        }
        out
    }

    /// Where it is written, by pressing it.
    fn help_spot(&self, b: &mut Block) {
        let (first, said) = self.what_to_do();
        // Pressing it opens the notes that say something already.
        let first = said.first().map(|(g, _)| *g).or(first);
        if let Some(thing) = first.and_then(|g| self.f.gear[g].thing) {
            let words = "If something goes wrong: what to do, and whom to call. Press to write it.";
            b.spot(rect(0., 0., b.w, b.h - 4.), What::Help(thing), words);
        }
    }

    /// What to do and whom to call, out of the notes of the way in and of the batteries. While
    /// nobody has written it, two lines to write on, with the mouse or with a pen.
    fn help(&self, w: f64) -> Block {
        let mut b = Block::sized(w, 0.);
        let (first, said) = self.what_to_do();
        if first.is_none() {
            return b;
        }
        b.eyebrow(0., 9., "If something goes wrong", w);
        let mut y = 26.;
        // A hair more room than they were broken for, so that none is found too wide.
        for line in self.help_lines(w) {
            b.text(0., y, &line, w + 1., BODY, None);
            y += BODY.step();
        }
        y += 2.;
        if said.is_empty() {
            b.text(0., y - 2., "What to do, and whom to call:", w, QUIET, None);
            for n in 1..=2 {
                b.rule(0., y - 2. + 18. * f64::from(n), w);
            }
            y += 40.;
        }
        b.h = y;
        self.help_spot(&mut b);
        b
    }

    /// The same across the page in columns, from this line on and in so much room. Says at
    /// which line the rest begins when that is not all, and on it that there is more.
    fn help_across(&self, from: usize, (w, room): (f64, f64), next: usize) -> (Block, Option<usize>) {
        const APART: f64 = 26.;
        let columns = ((w + APART) / (300. + APART)).floor().max(1.);
        let cw = (w + APART) / columns - APART;
        let columns = columns as usize;
        let lines = self.help_lines(cw);
        let left = lines.len().saturating_sub(from);
        let most = ((room - 30.) / BODY.step()).floor().max(2.) as usize;
        let is_all = left <= most * columns;
        let rows = if is_all { left.div_ceil(columns) } else { most - 1 }.max(1);
        let mut b = Block::sized(w, 0.);
        b.eyebrow(0., 9., "If something goes wrong", w);
        for (n, line) in lines.iter().skip(from).take(rows * columns).enumerate() {
            let (x, y) = ((n / rows) as f64 * (cw + APART), (n % rows) as f64 * BODY.step());
            b.text(x, 26. + y, line, cw + 1., BODY, None);
        }
        let mut y = 26. + rows as f64 * BODY.step();
        if !is_all {
            let words = format!("This continues on page {}.", next + 1);
            b.text_end(w, y, &words, w, NAME, None);
            y += BODY.step();
        }
        b.h = y + 2.;
        self.help_spot(&mut b);
        (b, (!is_all).then_some(from + rows * columns))
    }

    /// Pages of nothing else, where it is longer than what is on the page that was made before.
    fn help_pages(&self, mut from: Option<usize>, (w, h): (f64, f64), o: &SheetOptions) -> Vec<Block> {
        let inner = w - 2. * MARGIN;
        let mut out = Vec::new();
        while let Some(at) = from {
            let (made, rest) = self.help_across(at, (inner, h - MARGIN - FOOT - TOP), out.len() + 2);
            let mut page = Block::sized(w, h);
            self.page_head(&mut page, "What to do, continued", inner, o);
            page.put(made, MARGIN, TOP);
            out.push(page);
            from = rest;
        }
        out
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

    fn address_columns(w: f64) -> (usize, f64) {
        const APART: f64 = 26.;
        let columns = (((w + APART) / (250. + APART)).floor() as usize).max(1);
        (columns, (w + APART) / columns as f64 - APART)
    }

    /// A page of addresses, in as many columns as go.
    fn address_pages(&self, (w, h): (f64, f64), o: &SheetOptions) -> Vec<Block> {
        let all = self.addresses();
        let inner = w - 2. * MARGIN;
        let top = MARGIN + 44.;
        let rows = ((h - top - MARGIN - FOOT) / LINE).floor().max(1.) as usize;
        const APART: f64 = 26.;
        let (columns, cw) = Self::address_columns(inner);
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
        let nets = (2..=12).contains(&f.nets.len());
        let room = if nets { w * 0.25 } else { w - used - 12. };
        let used = used + 12. + b.text(MARGIN + used + 12., MARGIN + 14., &name, room, QUIET, None);
        // As many of the networks as go there.
        if nets {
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

fn doors(f: &Facts) -> HashSet<usize> {
    let services = f.design.document.iter().flat_map(|d| d.services.iter());
    let through = services.filter_map(|s| s.through_id.clone());
    through.filter_map(|id| f.design.at(&Key::Service(id))).collect()
}

fn plain(s: Style) -> Style {
    Style { part: super::marks::Part::Plain, ..s }
}

/// What a block on the pages after the first is made of, so that it can be made again in
/// another size.
#[derive(Clone)]
enum Source {
    Hosts(Vec<usize>),
    Loose(Vec<usize>),
    Power(Vec<usize>),
    Outside,
}

/// What goes on the pages after the first, with where it stands and the hosts on it.
struct Stand {
    place: usize,
    block: Block,
    hosts: Vec<usize>,
    /// Its place is named over it. Otherwise each host says where it is.
    named: bool,
    /// By its number, and how many blocks there are of the same.
    source: usize,
    of: usize,
}

/// A page while it is filled.
#[derive(Default)]
struct Draft {
    stands: Vec<Stand>,
    hosts: Vec<usize>,
    used: f64,
}

/// What the first page says of something that is told whole on another.
#[derive(Clone, PartialEq)]
struct Tile {
    name: String,
    /// Which of [`Facts::parts`] it is. Without one it is a page that none of them is on.
    part: Option<usize>,
    words: String,
    pages: Vec<usize>,
}

impl Tile {
    fn page_words(&self) -> String {
        let n = |p: &usize| (p + 1).to_string();
        match self.pages.as_slice() {
            [] => String::new(),
            [one] => format!("page {}", n(one)),
            [a, b] => format!("pages {} and {}", n(a), n(b)),
            [a, .., b] => format!("pages {} to {}", n(a), n(b)),
        }
    }
}

/// How a first page came out.
struct First {
    pages: Vec<Block>,
    /// How much of everything that was to be on it is: nothing when something is left out,
    /// and otherwise the rows of services in a summary.
    full: usize,
}

const TOP: f64 = MARGIN + 38.;
/// Room for the name of a place over what stands there.
const NAMED: f64 = 24.;
/// Between two summaries.
const APART: f64 = 10.;
/// How large a page of a large design may get.
const LARGER: std::ops::Range<usize> = 5..13;
/// And one that follows it, so that a page with little on it does not shout beside the others.
const FOLLOWING: std::ops::Range<usize> = 8..13;

impl Lay<'_> {
    /// Everything that the overview does not show whole, a place at a time.
    fn stands(&mut self, w: f64, sources: &mut Vec<Source>) -> Vec<Stand> {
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
            bands(place, whole).len() <= 2
                && !bands(place, whole).is_empty()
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
        let mut add = |place: usize, made: Vec<(Vec<usize>, Block)>, named: bool, source: Source| {
            let at = sources.len();
            let of = made.len();
            sources.push(source);
            let stands =
                made.into_iter().map(|(hosts, block)| Stand { place, block, hosts, named, source: at, of });
            out.extend(stands);
        };
        let mut last = 0;
        for batch in batches {
            let place = batch[0];
            last = place;
            let named = batch.len() == 1;
            let here: Vec<usize> = batch.iter().flat_map(|p| bands(*p, &self.whole)).collect();
            // A block with hosts begins something, and those without go on with it.
            let mut run: Vec<(Vec<usize>, Block)> = Vec::new();
            let mut blocks = self.hosts(&here, w, Dense::Each, Pairs::Whole).into_iter().peekable();
            while let Some(own) = blocks.next() {
                run.push(own);
                if blocks.peek().is_none_or(|b| !b.0.is_empty()) {
                    let hosts = run[0].0.clone();
                    let place = hosts.first().map_or(place, |h| f.gear[*h].place);
                    add(place, std::mem::take(&mut run), named, Source::Hosts(hosts));
                }
            }
            let loose: Vec<usize> = f.loose.iter().copied().filter(|g| f.gear[*g].place == place).collect();
            if !loose.is_empty() {
                let block = self.loose(&loose, w);
                add(place, vec![(Vec::new(), block)], named, Source::Loose(loose));
            }
            let own = |u: &usize| f.gear[f.batteries[*u].gear].place == place && !self.placed.contains(u);
            let batteries: Vec<usize> = (0..f.batteries.len()).filter(own).collect();
            if !batteries.is_empty() {
                let made = self.power(w, |u| batteries.contains(u));
                let made = made.into_iter().map(|b| (Vec::new(), b)).collect();
                add(place, made, named, Source::Power(batteries));
            }
        }
        if !self.elsewhere_told {
            let made: Vec<_> = self.outside_blocks(w).into_iter().map(|b| (Vec::new(), b)).collect();
            if !made.is_empty() {
                add(last, made, false, Source::Outside);
            }
        }
        out
    }

    /// Whether a block has the name of its place over it, after the one before.
    fn is_headed(&self, last: Option<usize>, place: usize, named: bool) -> bool {
        let empty = self.f.places.get(place).is_none_or(|p| p.is_empty());
        last != Some(place) && self.places_differ && named && !empty
    }

    fn drafts(&mut self, w: f64, room: f64, first: usize, sources: &mut Vec<Source>) -> Vec<Draft> {
        let f = self.f;
        let mut out: Vec<Draft> = Vec::new();
        for stand in self.stands(w, sources) {
            let site = |p: usize| f.sites.get(p).filter(|s| !s.is_empty());
            let last = out.last().and_then(|d| d.stands.last()).map(|s| s.place);
            let named = if self.is_headed(last, stand.place, stand.named) { NAMED } else { 0. };
            let far = last.and_then(site).zip(site(stand.place)).is_some_and(|(a, b)| a != b);
            // Another site begins another page, unless both together are little.
            let far = far && out.last().is_some_and(|d| d.used > room * 0.55);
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
            page.stands.push(stand);
        }
        out
    }

    /// The same page in larger type, when nothing on it is told on another as well and as much
    /// is told as before.
    fn larger(&mut self, draft: &Draft, sources: &[Source], (w, room): (f64, f64)) -> Option<Vec<Stand>> {
        let f = self.f;
        let whole =
            draft.stands.iter().all(|s| draft.stands.iter().filter(|o| o.source == s.source).count() == s.of);
        if !whole {
            return None;
        }
        let keep = (self.placed.clone(), self.used.clone(), self.most);
        // The batteries on it have to find their places again.
        let spots = draft.stands.iter().flat_map(|s| &s.block.spots);
        let shown: HashSet<usize> =
            spots.filter_map(|s| if let What::Thing(t) = s.what { Some(t) } else { None }).collect();
        let is_here = |u: &usize| f.gear[f.batteries[*u].gear].thing.is_some_and(|t| shown.contains(&t));
        let mine: Vec<usize> = (0..f.batteries.len()).filter(is_here).collect();
        self.placed.retain(|u| !mine.contains(u));
        self.most = room - NAMED;
        let mut out: Vec<Stand> = Vec::new();
        let mut done: HashSet<usize> = HashSet::new();
        let mut i = 0;
        while i < draft.stands.len() {
            let own = &draft.stands[i];
            i += 1;
            if !done.insert(own.source) {
                continue;
            }
            let (named, at) = (own.named, own.source);
            let blocks: Vec<(Vec<usize>, Block)> = match &sources[at] {
                Source::Hosts(first) => {
                    let mut hosts = first.clone();
                    // Those after it on this page may stand beside it again.
                    while let Some(next) = draft.stands.get(i) {
                        match &sources[next.source] {
                            _ if next.source == at || done.contains(&next.source) => {}
                            Source::Hosts(more)
                                if next.named == named && (!named || next.place == own.place) =>
                            {
                                done.insert(next.source);
                                hosts.extend(more);
                            }
                            _ => break,
                        }
                        i += 1;
                    }
                    self.hosts(&hosts, w, Dense::Each, Pairs::Whole)
                }
                Source::Loose(all) => vec![(Vec::new(), self.loose(all, w))],
                Source::Power(all) => {
                    self.power(w, |u| all.contains(u)).into_iter().map(|b| (Vec::new(), b)).collect()
                }
                Source::Outside => self.outside_blocks(w).into_iter().map(|b| (Vec::new(), b)).collect(),
            };
            for (hosts, block) in blocks {
                let place = hosts.first().map_or(own.place, |h| f.gear[*h].place);
                out.push(Stand { place, block, hosts, named, source: at, of: 0 });
            }
        }
        let mut used = 0.;
        let mut last = None;
        for stand in &out {
            let head = if self.is_headed(last, stand.place, stand.named) { NAMED } else { 0. };
            used += stand.block.h + head + GAP;
            last = Some(stand.place);
        }
        let same = keep.1.iter().all(|(h, d)| self.used.get(h).is_none_or(|n| n <= d));
        if used - GAP <= room && same && mine.iter().all(|u| self.placed.contains(u) || !keep.0.contains(u)) {
            self.most = keep.2;
            return Some(out);
        }
        (self.placed, self.used, self.most) = keep;
        None
    }

    fn several(&mut self, (w, h): (f64, f64), o: &SheetOptions, tolls: &Tolls) -> Vec<(Block, f64)> {
        let inner = w - 2. * MARGIN;
        let room = h - MARGIN - FOOT - TOP;
        self.whole.clear();
        self.page_of.clear();
        // How long the overview is depends on how many pages follow, and those on what it shows
        // whole. After a turn or two both stay as they are.
        let mut tiles: Vec<Tile> = Vec::new();
        let mut index = None;
        let mut shown = (0, 0);
        for turn in 0.. {
            self.most = room - NAMED;
            self.groups.clear();
            self.placed.clear();
            self.used.clear();
            let first = self.overview((w, h), o, tolls, (&tiles, index));
            let mut sources = Vec::new();
            let drafts = self.drafts(inner, room, first.pages.len(), &mut sources);
            let mut list = if self.told { Vec::new() } else { self.address_pages((w, h), o) };
            // On the last page, where that has room for all of them.
            let (columns, cw) = Self::address_columns(inner);
            let all = self.addresses();
            let high = 34. + all.len().div_ceil(columns) as f64 * LINE;
            let joined = list.len() == 1 && drafts.last().is_some_and(|d| d.used + high <= room);
            if joined {
                list.clear();
            }
            let titles = self.titles(&drafts);
            let before = (std::mem::take(&mut tiles), index, shown);
            shown = (first.pages.len(), drafts.len());
            tiles = self.tiles_of(&drafts, &titles, shown.0);
            index = (joined || !list.is_empty()).then_some(shown.0 + drafts.len() - usize::from(joined));
            self.page_of.clear();
            self.page_of.extend(self.whole.iter().map(|h| (*h, self.over)));
            for (n, draft) in drafts.iter().enumerate() {
                self.page_of.extend(draft.hosts.iter().map(|h| (*h, shown.0 + n)));
            }
            if turn < 5 && before != (tiles.clone(), index, shown) {
                continue;
            }
            // Where a page has room to spare, its type grows.
            let mut out: Vec<(Block, f64)> = Vec::new();
            let last = drafts.len();
            for (n, (draft, title)) in drafts.into_iter().zip(&titles).enumerate() {
                if joined && n + 1 == last {
                    let y = TOP + draft.used + 8.;
                    let mut page = self.page_of_stands(draft.stands, title, (w, h), o);
                    let y = y.max(page.marks.iter().map(|m| m.shape.bottom()).fold(0., f64::max) + 14.);
                    page.eyebrow(MARGIN, y + 9., "Find an address", inner);
                    for (c, some) in all.chunks(all.len().div_ceil(columns)).enumerate() {
                        self.index_lines(&mut page, some, MARGIN + c as f64 * (cw + 26.), y + 18., cw);
                    }
                    out.push((page, 1.));
                    continue;
                }
                let mut scales = SCALES[FOLLOWING].iter().filter(|_| draft.used < room * 0.8);
                let found = scales.find_map(|s| {
                    let page = (w / s - 2. * MARGIN, h / s - MARGIN - FOOT - TOP);
                    Some((self.larger(&draft, &sources, page)?, *s))
                });
                let (stands, s) = found.unwrap_or((draft.stands, 1.));
                out.push((self.page_of_stands(stands, title, (w / s, h / s), o), s));
            }
            let mut pages: Vec<(Block, f64)> = Vec::new();
            pages.extend(self.grown(first, (w, h), o, tolls, (&tiles, index)));
            pages.append(&mut out);
            pages.extend(list.into_iter().map(|b| (b, 1.)));
            return pages;
        }
        Vec::new()
    }

    /// The overview in the largest type in which it says as much.
    fn grown(
        &mut self,
        first: First,
        (w, h): (f64, f64),
        o: &SheetOptions,
        tolls: &Tolls,
        tiles: (&[Tile], Option<usize>),
    ) -> Vec<(Block, f64)> {
        let plain = |pages: Vec<Block>| pages.into_iter().map(|b| (b, 1.)).collect();
        if first.full == 0 || first.pages.len() > 1 {
            return plain(first.pages);
        }
        let keep = (self.whole.clone(), self.told, self.elsewhere_told, self.used.clone());
        for s in &SCALES[LARGER] {
            self.used.clear();
            let mut made = self.overview((w / s, h / s), o, tolls, tiles);
            let same = self.used.iter().all(|(h, d)| keep.3.get(h).is_none_or(|k| d <= k));
            let told = (&self.whole, self.told, self.elsewhere_told) == (&keep.0, keep.1, keep.2);
            if made.full >= first.full && same && told && made.pages.len() == 1 {
                return made.pages.pop().map(|b| (b, *s)).into_iter().collect();
            }
        }
        (self.whole, self.told, self.elsewhere_told, self.used) = keep;
        plain(first.pages)
    }

    fn page_of_stands(&self, stands: Vec<Stand>, title: &str, (w, h): (f64, f64), o: &SheetOptions) -> Block {
        let f = self.f;
        let inner = w - 2. * MARGIN;
        let room = h - MARGIN - FOOT - TOP;
        let mut page = Block::sized(w, h);
        self.page_head(&mut page, title, inner, o);
        let several = stands.iter().any(|s| s.place != stands[0].place);
        let used: f64 = stands.iter().map(|s| s.block.h + GAP).sum();
        let extra = ((room - used).max(0.) / stands.len().max(1) as f64).min(12.);
        let heads = if several {
            let mut last = None;
            let head = |s: &Stand| {
                let own = self.is_headed(last, s.place, s.named);
                last = Some(s.place);
                own
            };
            stands.iter().map(head).filter(|h| *h).count() as f64 * NAMED
        } else {
            0.
        };
        let extra = if used + heads + extra * stands.len() as f64 > room { 0. } else { extra };
        let mut y = TOP;
        let mut last = None;
        for stand in stands {
            if several && self.is_headed(last, stand.place, stand.named) {
                page.eyebrow(MARGIN, y + 9., &f.places[stand.place], inner);
                y += NAMED;
            }
            last = Some(stand.place);
            let high = stand.block.h;
            page.put(stand.block, MARGIN, y);
            y += high + GAP + extra;
        }
        page
    }

    /// What the pages are called. Several of one place are told apart by a number.
    fn titles(&self, drafts: &[Draft]) -> Vec<String> {
        let plain: Vec<String> = drafts.iter().map(|d| self.title_of(d)).collect();
        let number = |(n, title): (usize, &String)| {
            let same = plain.iter().filter(|t| *t == title).count();
            let at = plain[..=n].iter().filter(|t| *t == title).count();
            if same > 1 { format!("{title}, {at} of {same}") } else { title.clone() }
        };
        plain.iter().enumerate().map(number).collect()
    }

    /// What the first page has to say of the others: each part of the design that is told on
    /// one of them, and each page that no part is on.
    fn tiles_of(&self, drafts: &[Draft], titles: &[String], first: usize) -> Vec<Tile> {
        let f = self.f;
        let on: Vec<HashSet<usize>> =
            drafts.iter().map(|d| self.things_on(d).into_iter().collect()).collect();
        let mut out: Vec<Tile> = Vec::new();
        for (i, part) in f.parts.iter().enumerate() {
            // Not where only one or two of many are named.
            let is_on = |all: &HashSet<usize>| {
                let own = part.gear.iter().filter_map(|g| f.gear[*g].thing);
                let some = own.filter(|t| all.contains(t)).count();
                some > 0 && some * 5 >= part.gear.len()
            };
            let pages: Vec<usize> = (0..on.len()).filter(|n| is_on(&on[*n])).map(|n| first + n).collect();
            if !pages.is_empty() {
                out.push(Tile { name: part.name.clone(), part: Some(i), words: String::new(), pages });
            }
        }
        for (n, draft) in drafts.iter().enumerate() {
            if !out.iter().any(|t| t.pages.contains(&(first + n))) {
                let words = self.words_of(draft);
                out.push(Tile { name: titles[n].clone(), part: None, words, pages: vec![first + n] });
            }
        }
        out
    }

    fn title_of(&self, draft: &Draft) -> String {
        let f = self.f;
        let mut there: Vec<&str> = Vec::new();
        let hosts = draft.hosts.iter().map(|h| f.gear[*h].place);
        let blocks = draft.stands.iter().filter(|b| b.named).map(|b| b.place);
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
            let things = draft.stands.iter().flat_map(|b| &b.block.spots).filter_map(|s| match s.what {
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

    fn things_on(&self, draft: &Draft) -> Vec<usize> {
        let mut all: Vec<usize> = Vec::new();
        for spot in draft.stands.iter().flat_map(|s| &s.block.spots) {
            match spot.what {
                What::Thing(t) => all.push(t),
                What::Group(g) => all.extend(self.groups.get(g).into_iter().flatten()),
                What::Page(_) | What::Help(_) => {}
            }
        }
        all.sort_unstable();
        all.dedup();
        all
    }

    /// What there is on a page, counted.
    fn words_of(&self, draft: &Draft) -> String {
        let all = self.things_on(draft);
        let gear = all.iter().filter_map(|t| self.f.at(self.f.design.things[*t].key.device()?));
        let services = all.iter().filter(|t| self.f.design.things[**t].is == Is::Service).count();
        let kinds = self.f.kinds(gear);
        let services = if services > 0 { names::plural(services, "service") } else { String::new() };
        [services, kinds].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", ")
    }

    // ---- the first page ------------------------------------------------------------------

    /// One part of the design in short: what stands there, what it hangs on, what runs there,
    /// and what stops without it. No higher than `most`, and with
    /// so many rows of services.
    fn tile(&self, tile: &Tile, w: f64, (most, rows): (f64, usize), tolls: &Tolls) -> Block {
        let f = self.f;
        let mut b = Block::sized(w, 0.);
        b.card(rect(0., 0., w, 0.), None);
        let page = tile.page_words();
        let taken = DIM.width(&page) + 8.;
        let gear: &[usize] = tile.part.map_or(&[], |p| &f.parts[p].gear);
        let mut say = tile.name.clone();
        let mut y = 18.;
        y +=
            b.lines((11., y), &tile.name, w - 22. - taken, 2, Style { size: 13., ..plain(NAME) }, None) - 14.;
        b.text_end(w - 11., 18., &page, taken, DIM, None);
        if gear.is_empty() || most < 80. {
            let words = if gear.is_empty() { tile.words.clone() } else { f.kinds(gear.iter().copied()) };
            y += 12.;
            y += b.lines((11., y), &words, w - 22., 2, QUIET, None);
            say += &format!(", {words}");
        }
        let toll = tile.part.and_then(|p| tolls.parts.get(p)).filter(|t| t.0 + t.1 > 0);
        let floor = most - if toll.is_some() { 24. } else { 8. };
        if !gear.is_empty() && most >= 80. {
            let words = f.kinds(gear.iter().copied());
            say += &format!(", {words}");
            y = self.crowd(&mut b, gear, y + 7., w, floor);
            // What the hosts on it hang on.
            let hosts: Vec<usize> =
                gear.iter().copied().filter(|g| self.is_band(*g) || gear.len() == 1).collect();
            let hangs: Vec<(usize, String)> = hosts
                .iter()
                .map(|g| (*g, self.hangs(*g)))
                .filter(|(g, h)| {
                    !h.is_empty() && !f.gear[*g].up.as_ref().is_some_and(|u| gear.contains(&u.0))
                })
                .collect();
            let room = ((floor - y) / 13.).floor().clamp(0., 40.) as usize;
            let lines = hangs.len().min(4).min(room);
            for (g, on) in hangs.iter().take(lines) {
                let own = &f.gear[*g];
                y += 13.;
                let line = if gear.len() == 1 { format!("on {on}") } else { format!("{} on {on}", own.name) };
                b.text(11., y, &line, w - 22., QUIET, None);
            }
            y = self.list_of(&mut b, gear, y + 6., w, (floor, rows));
        }
        if let Some((services, cut)) = toll {
            let words = lost_words(*services, *cut);
            y += 6.;
            b.fill(rect(11., y + 2.5, 3., 9.), 1.5, Tone::Bad, None);
            let one = tile.part.is_some_and(|p| f.parts[p].is_one);
            let without = if one { "Without it" } else { "Without them" };
            b.text(19., y + 11., &format!("{without} {words}"), w - 30., BODY, None);
            say += &format!(". {without} {words}");
            y += 16.;
        }
        b.h = (y + 6.).max(46.);
        if let Some(Shape::Rect { rect, .. }) = b.marks.first_mut().map(|m| &mut m.shape) {
            rect.height = b.h;
        }
        let to = tile.pages.first().copied().unwrap_or(0);
        b.spot(rect(0., 0., w, b.h), What::Page(to), format!("{say}, {page}"));
        b
    }

    /// Each kind of thing with how many there are, side by side.
    fn crowd(&self, b: &mut Block, gear: &[usize], y: f64, w: f64, floor: f64) -> f64 {
        let f = self.f;
        let mut kinds: Vec<(usize, usize)> = Vec::new();
        for g in gear {
            match kinds.iter_mut().find(|k| f.gear[k.0].kind == f.gear[*g].kind) {
                Some(kind) => kind.1 += 1,
                None => kinds.push((*g, 1)),
            }
        }
        if let [(only, 1)] = kinds.as_slice() {
            // One machine says what it is.
            let own = &f.gear[*only];
            b.mark(Shape::Model { look: own.look, at: pt(9., y - 2.), side: 38. }, own.thing);
            b.text(54., y + 13., &own.role, w - 65., BODY, None);
            self.known_in_line(b, *only, 54., y + 26., w - 65.);
            return y + 38.;
        }
        kinds.sort_by_key(|k| std::cmp::Reverse(k.1));
        let (mut x, mut y) = (11., y);
        let cells: Vec<(usize, String, String, f64)> = kinds
            .iter()
            .map(|(g, n)| {
                let words = super::read::many(&f.gear[*g].kind, *n);
                let word = words.split_once(' ').map_or("", |w| w.1).to_owned();
                let wide = 36. + QUIET.width(&word).max(NAME.width(&n.to_string())) + 14.;
                (*g, n.to_string(), word, wide)
            })
            .collect();
        for (n, (g, number, word, wide)) in cells.iter().enumerate() {
            if x + wide > w && x > 11. {
                if y + 68. > floor {
                    let left = cells.len() - n;
                    b.text(
                        11.,
                        y + 42.,
                        &format!("and {}", names::plural(left, "other kind")),
                        w - 22.,
                        QUIET,
                        None,
                    );
                    return y + 46.;
                }
                (x, y) = (11., y + 34.);
            }
            b.mark(Shape::Model { look: f.gear[*g].look, at: pt(x - 2., y), side: 32. }, None);
            b.text(x + 35., y + 14., number, wide - 36., plain(NAME), None);
            b.text(x + 35., y + 25.5, word, wide - 36., QUIET, None);
            x += wide;
        }
        y + 34.
    }

    /// What runs on these, each with its symbol, as many as go.
    fn list_of(&self, b: &mut Block, gear: &[usize], y: f64, w: f64, (floor, most): (f64, usize)) -> f64 {
        let design = &self.f.design;
        let things =
            gear.iter().filter(|g| self.f.gear[**g].services > 0).filter_map(|g| self.f.gear[*g].thing);
        let mut all: Vec<usize> = things.flat_map(|t| self.listed_on(t)).collect();
        if all.is_empty() {
            return y - 4.;
        }
        // What most others need is what one should know of first.
        all.sort_by_key(|t| std::cmp::Reverse(design.users(*t).len()));
        let widest = all.iter().map(|t| BODY.width(&self.name(*t))).fold(0., f64::max);
        let columns = (((w - 22. + 10.) / (widest + 30.).clamp(110., 230.)).floor() as usize).max(1);
        let cw = (w - 22. + 10.) / columns as f64;
        let rows = ((floor - y) / 17.).floor().clamp(0., most as f64) as usize;
        if rows == 0 {
            return y - 4.;
        }
        let shown = if all.len() > rows * columns { rows * columns - 1 } else { all.len() };
        for n in 0..shown.min(all.len()) + usize::from(shown < all.len()) {
            let (x, y) = (11. + (n % columns) as f64 * cw, y + (n / columns) as f64 * 17.);
            if n == shown {
                let words = match shown {
                    0 => names::plural(gear.iter().map(|g| self.f.gear[*g].services).sum(), "service"),
                    n => format!("and {} more", all.len() - n),
                };
                b.text(x, y + 11.5, &words, cw - 10., QUIET, None);
                break;
            }
            self.symbol(b, all[n], x, y, 14.);
            let style = Style { part: super::marks::Part::Name, ..BODY };
            b.text(x + 19., y + 11.5, &self.name(all[n]), cw - 29., style, Some(all[n]));
        }
        y + (shown.min(all.len()) + usize::from(shown < all.len())).div_ceil(columns) as f64 * 17.
    }

    /// Summaries side by side, and how many rows of services are on each at most.
    fn tiles(&self, tiles: &[Tile], w: f64, h: f64, tolls: &Tolls) -> (Block, usize) {
        if tiles.len() >= 8
            && let Some(plan) = self.plan(tiles, w, h, tolls)
        {
            return plan;
        }
        let count = tiles.len();
        let widest = ((w + APART) / (250. + APART)).floor().max(1.) as usize;
        let across = |columns: usize| (w + APART) / columns as f64 - APART;
        let most = widest.min(count).max(1);
        // Each goes where the column is shortest so far, as high as it likes to be. The columns
        // that all end at much the same height leave the least empty.
        // Of what runs there as much is named as there is room for.
        let mut best: Option<(f64, usize, Vec<Vec<Block>>)> = None;
        const ROWS: [usize; 7] = [40, 20, 14, 10, 7, 4, 2];
        let ways = ROWS.iter().flat_map(|r| (1..=most).map(move |c| (*r, c)));
        for (rows, columns) in ways.filter(|(_, c)| across(*c) <= 640. || *c == most) {
            if best.as_ref().is_some_and(|b| b.1 > rows) {
                break;
            }
            let mut stacks: Vec<Vec<Block>> = vec![Vec::new(); columns];
            let mut ends = vec![0f64; columns];
            for own in tiles {
                let made = self.tile(own, across(columns), (f64::INFINITY, rows), tolls);
                let at = (0..columns).min_by(|a, b| (ends[*a] + 1.).total_cmp(&(ends[*b] + 1.))).unwrap_or(0);
                ends[at] += made.h + APART;
                stacks[at].push(made);
            }
            let high = ends.iter().copied().fold(0., f64::max) - APART;
            if high > h {
                continue;
            }
            let bare: f64 = ends.iter().map(|e| (high + APART - e) * across(columns)).sum();
            // Room that is left below counts as well, but less.
            let score = bare + (h - high) * w * 0.5;
            if best.as_ref().is_none_or(|b| score < b.0) {
                best = Some((score, rows, stacks));
            }
        }
        if let Some((_, rows, stacks)) = best {
            let mut b = Block::sized(w, 0.);
            let columns = stacks.len();
            let high = |s: &Vec<Block>| s.iter().map(|b| b.h + APART).sum::<f64>() - APART;
            b.h = stacks.iter().map(high).fold(0., f64::max);
            for (n, stack) in stacks.into_iter().enumerate() {
                // A little that is missing at the end of a column goes to its last card.
                let short = b.h - high(&stack);
                let count = stack.len();
                let mut y = 0.;
                for (i, mut made) in stack.into_iter().enumerate() {
                    if i + 1 == count && short <= 60. {
                        made.h += short;
                        if let Some(Shape::Rect { rect, .. }) = made.marks.first_mut().map(|m| &mut m.shape) {
                            rect.height = made.h;
                        }
                        made.spots.iter_mut().for_each(|s| s.at.height = made.h);
                    }
                    let high = made.h;
                    b.put(made, n as f64 * (across(columns) + APART), y);
                    y += high + APART;
                }
            }
            return (b, rows);
        }
        // More than goes there: each gives up some of what it would like.
        let columns = most;
        let wants: Vec<f64> =
            tiles.iter().map(|t| self.tile(t, across(columns), (f64::INFINITY, 40), tolls).h).collect();
        let mut rows: Vec<f64> =
            wants.chunks(columns).map(|row| row.iter().copied().fold(0., f64::max)).collect();
        let least = 46f64;
        let room = h - APART * (rows.len() as f64 - 1.);
        let more: f64 = rows.iter().map(|r| (r - least).max(0.)).sum();
        let part = ((room - least * rows.len() as f64) / more.max(1.)).clamp(0., 1.);
        rows.iter_mut().for_each(|r| *r = least + (*r - least).max(0.) * part);
        let total = |rows: &[f64]| rows.iter().map(|h| h + APART).sum::<f64>() - APART;
        let mut b = Block::sized(w, total(&rows));
        let mut y = 0.;
        for (row, high) in tiles.chunks(columns).zip(&rows) {
            for (n, own) in row.iter().enumerate() {
                let mut made = self.tile(own, across(columns), (*high, 40), tolls);
                if let Some(Shape::Rect { rect, .. }) = made.marks.first_mut().map(|m| &mut m.shape) {
                    rect.height = *high;
                }
                made.spots.iter_mut().for_each(|s| s.at.height = *high);
                b.put(made, n as f64 * (across(columns) + APART), y);
            }
            y += high + APART;
        }
        (b, 0)
    }

    /// Racks in their rows, each with what is in it at its height.
    fn plan(&self, tiles: &[Tile], w: f64, h: f64, tolls: &Tolls) -> Option<(Block, usize)> {
        let f = self.f;
        let document = f.design.document.as_ref()?;
        let rack = |t: &Tile| f.parts[t.part?].rack.clone();
        // One or two that are in no rack, such as the core of it, stand among them.
        let racks: Vec<Option<(Id, i32)>> = tiles.iter().map(rack).collect();
        if racks.iter().flatten().count() + 2 < racks.len() {
            return None;
        }
        // Those whose names begin the same stand in a row.
        let stem = |t: &Tile| t.name.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end().to_owned();
        let mut rows: Vec<(String, Vec<usize>)> = Vec::new();
        for (i, tile) in tiles.iter().enumerate() {
            let own = stem(tile);
            match rows.last_mut().filter(|r| r.0 == own && r.1.len() < 14) {
                Some(row) => row.1.push(i),
                None => rows.push((own, vec![i])),
            }
        }
        if rows.len() * 3 > tiles.len() {
            rows = (0..tiles.len())
                .collect::<Vec<_>>()
                .chunks(10)
                .map(|c| (String::new(), c.to_vec()))
                .collect();
        }
        let across = rows.iter().map(|r| r.1.len()).max()?;
        const NEAR: f64 = 8.;
        let cw = ((w + NEAR) / across as f64 - NEAR).min(220.);
        let high = ((h + NEAR) / rows.len() as f64 - NEAR).min(150.);
        if cw < 100. || high < 52. {
            return None;
        }
        let mut b = Block::sized(w, rows.len() as f64 * (high + NEAR) - NEAR);
        // The rack itself, and where the words beside it begin.
        let (thin, from) = if cw < 124. { (18., 32.) } else { (30., 46.) };
        for (n, (_, row)) in rows.iter().enumerate() {
            for (k, i) in row.iter().enumerate() {
                let (tile, units) = (&tiles[*i], racks[*i].as_ref().map(|r| r.1));
                let (x, y) = (k as f64 * (cw + NEAR), n as f64 * (high + NEAR));
                let part = &f.parts[tile.part?];
                let mut own = Block::sized(cw, high);
                own.card(rect(0., 0., cw, high), None);
                let tall = high - 16.;
                let (from, units) =
                    if let Some(units) = units { (from, units.clamp(1, 1000)) } else { (10., 0) };
                let step = tall / f64::from(units.max(1));
                let frame = Shape::Rect {
                    rect: rect(8., 8., thin, tall),
                    radius: 1.5,
                    fill: Some(Tone::Wash),
                    edge: Some((Tone::Edge, 1.)),
                    dashed: false,
                };
                if units > 0 {
                    own.mark(frame, None);
                }
                for g in part.gear.iter().filter(|_| units > 0) {
                    let gear = &f.gear[*g];
                    let Some(device) = document.devices.get(gear.id.as_str()) else { continue };
                    let Some(at) = device.ru.filter(|r| (1..=units).contains(r)) else { continue };
                    let span = f64::from(device.ru_span.unwrap_or(1).clamp(1, units));
                    let thick = (step * span - step * 0.3).max(0.8);
                    let mid = 8. + tall - (f64::from(at - 1) + span / 2.) * step;
                    let tone = if gear.is_net() { Tone::Ink } else { Tone::Cable };
                    let shape = Shape::Line {
                        from: pt(10.5, mid),
                        to: pt(5.5 + thin, mid),
                        width: thick,
                        tone,
                        dashed: false,
                    };
                    let part = super::marks::Part::Frame;
                    own.marks.push(super::marks::Mark { shape, owner: gear.thing, part });
                }
                let left = cw - from - 5.;
                let mut say = tile.name.clone();
                own.text(from, 20., &tile.name, left, plain(NAME), None);
                let services: usize = part.gear.iter().map(|g| f.gear[*g].services).sum();
                let kinds = f.kinds(part.gear.iter().copied());
                let mut lines: Vec<String> = kinds.split(", ").map(str::to_owned).collect();
                lines.truncate(2);
                if services > 0 {
                    lines.push(names::plural(services, "service"));
                }
                if let Some((services, cut)) =
                    tile.part.and_then(|p| tolls.parts.get(p)).filter(|t| t.0 + t.1 > 0)
                {
                    say += &format!(". Without it {}", lost_words(*services, *cut));
                }
                // The page is there however low it is.
                let most = ((high - 26.) / 12.5).floor().max(1.) as usize;
                lines.truncate(most - 1);
                lines.push(tile.page_words());
                for (n, line) in lines.iter().take(most).enumerate() {
                    own.text(from, 34. + n as f64 * 12.5, line, left, QUIET, None);
                }
                let to = tile.pages.first().copied().unwrap_or(0);
                own.spot(
                    rect(0., 0., cw, high),
                    What::Page(to),
                    format!("{say}, {kinds}, {}", tile.page_words()),
                );
                b.put(own, x, y);
            }
        }
        Some((b, if high >= 84. { 40 } else { 0 }))
    }

    /// The whole design on one page, or a few: its networks, how it hangs together, what is
    /// where, and what takes the most with it.
    fn overview(
        &mut self,
        (w, h): (f64, f64),
        o: &SheetOptions,
        tolls: &Tolls,
        (tiles, index): (&[Tile], Option<usize>),
    ) -> First {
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
        // What somebody has written for a bad day is on the first page, whatever else has no room.
        self.help_told = !self.what_to_do().1.is_empty();
        let mut left = if f.ways.is_empty() && !self.help_told { 0. } else { 266. };
        // More than there is room for beside the rest has a page to itself, and more yet several.
        let ways: f64 = f.ways.iter().map(|w| w.chain.len() as f64 * 60. + 26.).sum();
        let mut before = Vec::new();
        if self.help_told && y + ways + self.help(left).h + 30. > bottom {
            let (made, rest) = self.help_across(0, (inner, bottom - y), 1);
            page.put(made, MARGIN, y);
            before.push(std::mem::replace(&mut page, Block::sized(w, h)));
            before.extend(self.help_pages(rest, (w, h), o));
            self.page_head(&mut page, "How it hangs together", inner, o);
            y = TOP;
            if f.ways.is_empty() {
                left = 0.;
            }
        }
        self.over = before.len();
        let gap = if left > 0. { 18. } else { 0. };
        let (x, main) = (MARGIN + left + gap, inner - left - gap);
        // The backbone: whatever leads to something that leads on, and every beginning.
        let spine: Vec<usize> = f
            .bands
            .iter()
            .copied()
            .filter(|b| f.gear[*b].down.iter().any(|d| self.is_band(*d)) || f.gear[*b].up.is_none())
            .collect();
        // What is where has its place under the backbone, as long as there is not too much of it.
        let columns = ((inner + 10.) / 260.).floor().max(1.) as usize;
        let list = 16. + (tiles.len().div_ceil(columns) as f64 * 100.).min((bottom - y) * 0.42);
        let foot = 74.
            + if tolls.off.is_some() { 30. } else { 0. }
            + if tolls.planned.is_some() { 20. } else { 0. }
            + if tolls.granted.is_some() { 30. } else { 0. }
            + if tiles.is_empty() { 0. } else { list };
        self.brief = true;
        let mut made = Vec::new();
        let base = self.groups.len();
        for (from, pairs) in
            [(Dense::Each, Pairs::Whole), (Dense::Kind, Pairs::Whole), (Dense::Counted, Pairs::Whole)]
        {
            self.whole.clear();
            self.groups.truncate(base);
            made = self.hosts(&spine, main, from, pairs);
            if y + made.iter().map(|b| b.1.h + GAP).sum::<f64>() + foot <= bottom {
                break;
            }
        }
        self.brief = false;
        let mut full = 40;
        let beside = made.first().map_or(0., |b| b.1.h.min(170.));
        let top = y;
        let mut left_end = top;
        let mut help = self.help(left);
        if left > 0. {
            if !f.ways.is_empty() {
                let way = self.way_in(left, beside, gap);
                left_end = top + way.h + 12.;
                page.put(way, MARGIN, top - 2.);
            }
            if self.help_told && before.is_empty() {
                let written = std::mem::replace(&mut help, Block::sized(left, 0.));
                if left_end > top {
                    page.rule(MARGIN, left_end - 4., left);
                    left_end += 8.;
                }
                let high = written.h;
                page.put(written, MARGIN, left_end);
                left_end += high + 10.;
            }
            let outsiders = self.outsiders(left);
            if outsiders.h > 0. && left_end + outsiders.h < bottom {
                let high = outsiders.h;
                page.rule(MARGIN, left_end - 4., left);
                page.put(outsiders, MARGIN, left_end + 6.);
                left_end += high + 18.;
            }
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
                full = 0;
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
        // The empty lines, beside what is there anyway.
        if left > 0. && help.h > 0. && !self.help_told && left_end + help.h + 10. <= y {
            page.rule(MARGIN, left_end - 4., left);
            let high = help.h;
            page.put(help, MARGIN, left_end + 8.);
            left_end += high + 18.;
        }
        // Under both columns, or under the right one alone where the left is much longer.
        let aside = left > 0. && left_end > y + 90.;
        let (x, across, y) = if aside { (x, main, y + 4.) } else { (MARGIN, inner, y.max(left_end) + 6.) };
        let stops = self.stops(tolls, across);
        let mut y = y;
        let mut pages = vec![page];
        if !tiles.is_empty() || index.is_some() {
            if let Some(page) = pages.last_mut() {
                let used = page.eyebrow(x, y + 9., "What is where", across);
                if let Some(at) = index {
                    let words = format!("Every address, from A to Z: page {}", at + 1);
                    let wide = QUIET.width(&words);
                    page.text_end(x + across, y + 9., &words, across - used - 20., QUIET, None);
                    page.spot(rect(x + across - wide, y - 2., wide, 14.), What::Page(at), words);
                }
            }
            y += 16.;
            let room = bottom - y - if stops.h > 0. { stops.h + 14. } else { 0. };
            let least = tiles.len().div_ceil(((across + APART) / 260.).floor().max(1.) as usize) as f64 * 56.;
            if tiles.len() >= 8 && self.plan(tiles, across, room, tolls).is_some() || least <= room {
                let (made, whole) = self.tiles(tiles, across, room, tolls);
                full = full.min(whole);
                let high = made.h;
                if let Some(page) = pages.last_mut() {
                    page.put(made, x, y);
                }
                y += high + 14.;
            } else {
                full = 0;
                y = self.listed(&mut pages, tiles, (w, h), (x, across, y), o);
            }
        }
        if stops.h > 0. {
            let (mut x, mut stops) = (x, stops);
            if y + stops.h > bottom {
                let mut next = Block::sized(w, h);
                self.page_head(&mut next, "If it stops", inner, o);
                pages.push(next);
                (x, y) = (MARGIN, TOP);
                stops = self.stops(tolls, inner);
            }
            if let Some(page) = pages.last_mut() {
                page.put(stops, x, y);
            }
        }
        before.append(&mut pages);
        First { pages: before, full }
    }

    /// The same as a list over as many pages as it takes.
    fn listed(
        &self,
        pages: &mut Vec<Block>,
        tiles: &[Tile],
        (w, h): (f64, f64),
        (x, across, y): (f64, f64, f64),
        o: &SheetOptions,
    ) -> f64 {
        let inner = w - 2. * MARGIN;
        let bottom = h - MARGIN - FOOT;
        let (mut x, mut across, mut y) = (x, across, y);
        let mut rest = tiles;
        while !rest.is_empty() {
            let columns = ((across + 10.) / 230.).floor().max(1.) as usize;
            let cw = (across + 10.) / columns as f64 - 10.;
            if y + 48. > bottom {
                let mut next = Block::sized(w, h);
                self.page_head(&mut next, "What is where", inner, o);
                pages.push(next);
                (x, across, y) = (MARGIN, inner, TOP);
                continue;
            }
            let Some(page) = pages.last_mut() else { break };
            let (row, after) = rest.split_at(columns.min(rest.len()));
            for (c, own) in row.iter().enumerate() {
                let mut made = self.tile(own, cw, (46., 0), &Tolls::default());
                if let Some(Shape::Rect { rect, .. }) = made.marks.first_mut().map(|m| &mut m.shape) {
                    rect.height = 46.;
                }
                page.put(made, x + c as f64 * (cw + 10.), y);
            }
            rest = after;
            y += 54.;
        }
        y + 6.
    }
}

/// How the line begins that says what a service needs.
pub(super) const NEEDS: &str = "\u{2192} needs ";

/// Said at the foot of a page that has no room for that.
const LEFT_OUT: &str = "What services need is left out where there is no room for it.";

/// How a line begins that was written in the export window. There it says so, and among the notes of
/// a device it would not be known for what it is without.
pub const IF_WRONG: &str = "If something goes wrong:";

/// The things whose notes say what to do, the way in first, and what they say.
pub(super) fn what_to_do(f: &Facts) -> (Option<usize>, Vec<(usize, &str)>) {
    let own = f.ways.iter().flat_map(|w| w.chain.iter().chain(&w.edges)).chain(f.bands.first());
    let mut all: Vec<usize> = Vec::new();
    for g in own.copied().chain(f.batteries.iter().map(|b| b.gear)) {
        if !all.contains(&g) {
            all.push(g);
        }
    }
    let notes = |g: &usize| Some((*g, f.gear[*g].help.as_ref()?.1.as_str()));
    (all.first().copied(), all.iter().filter_map(notes).take(4).collect())
}

/// "14 services stop and 20 devices are cut off"
fn lost_words(services: usize, cut: usize) -> String {
    let stop = names::plural_as(services, "service stops", "services stop");
    let off = names::plural_as(cut, "device is cut off", "devices are cut off");
    match (services, cut) {
        (_, 0) => stop,
        (0, _) => off,
        _ => format!("{stop} and {off}"),
    }
}

/// Lays the whole Sheet out on paper of this size.
pub fn lay(f: &Facts, paper: (f64, f64), o: &SheetOptions, tolls: &Tolls, logo: f64) -> Sheet {
    let mut lay = Lay { logo_room: logo, ..Lay::new(f) };
    let mut found: Option<(Block, bool, f64)> = None;
    if f.gear.len() < 400 {
        let at = |lay: &mut Lay, scale: f64, way: (Pairs, Dense)| {
            let mut made = None;
            // Beside the rest, and across the page when it is too long for that.
            for wide in [false, true] {
                lay.help_wide = wide;
                made = made.or_else(|| lay.single((paper.0 / scale, paper.1 / scale), o, tolls, way));
            }
            made.map(|(block, fits)| (block, fits, scale))
        };
        // With all that is known of each service, or with a line for it, before there is more
        // than one page.
        let mut way = (Pairs::No, Dense::Each);
        for (short, tight, pairs, from) in [
            (false, false, Pairs::No, Dense::Each),
            (false, false, Pairs::Whole, Dense::Each),
            (false, false, Pairs::Tight, Dense::Each),
            (true, false, Pairs::Tight, Dense::Each),
            (true, true, Pairs::Tight, Dense::Each),
            (true, true, Pairs::Tight, Dense::Kind),
        ] {
            (lay.short, lay.tight, way) = (short, tight, (pairs, from));
            found = at(&mut lay, 1., way);
            if found.is_some() {
                break;
            }
        }
        if let Some((_, whole, _)) = found {
            // As large as it goes with as much on it as in the least type.
            let least = lay.used.clone();
            let full = !lay.short && way.0 != Pairs::Tight;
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
            // A page that is half empty has room to tell one by one what is counted on it.
            let counted = lay.used.values().any(|d| *d > Dense::Each);
            if counted && lay.filled < 0.72 {
                let mut more = None;
                for (spread, roomy) in [(true, false), (false, true)] {
                    (lay.spread, lay.roomy) = (spread, roomy);
                    let from = if spread { Dense::Each } else { way.1 };
                    more = SCALES[LARGER.start..]
                        .iter()
                        .find_map(|s| at(&mut lay, *s, (Pairs::No, from)).filter(|made| made.1 || !whole));
                    if more.is_some() {
                        break;
                    }
                    (lay.spread, lay.roomy) = (false, false);
                }
                found = more.or_else(|| {
                    let scale = found.as_ref().map_or(1., |f| f.2);
                    let ways = [way, (Pairs::No, way.1), (Pairs::Whole, way.1)];
                    ways.into_iter().find_map(|way| at(&mut lay, scale, way))
                });
            }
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
            (lay.short, lay.tight) = (false, false);
            pages = lay.several(paper, o, tolls);
        }
    }
    let count = pages.len();
    let without = lay.without_needs(&pages);
    let who: Vec<String> =
        [super::day(&o.date), names::short(&o.author, 80)].into_iter().filter(|t| !t.is_empty()).collect();
    let made = pages
        .into_iter()
        .enumerate()
        .map(|(n, (mut page, scale))| {
            let (w, h) = (page.w, page.h);
            let used = page.marks.iter().map(|m| m.shape.bottom()).fold(0., f64::max);
            let y = h - MARGIN + 8.;
            let who = format!("NexMap \u{b7} {}", who.join(" \u{b7} "));
            let taken = page.text(MARGIN, y, &who, w * 0.6, SMALL, None);
            if count > 1 {
                page.text_end(w - MARGIN, y, &format!("Page {} of {count}", n + 1), 120., SMALL, None);
            }
            let unsettled = f.unsettled.as_deref().filter(|_| n == 0);
            let left_out = without.contains(&n).then_some(LEFT_OUT);
            let words: Vec<&str> = unsettled.into_iter().chain(left_out).collect();
            if !words.is_empty() {
                let words = words.join(" ");
                let end = w - MARGIN - if count > 1 { 80. } else { 0. };
                let wide = SMALL.width(&words);
                let is_beside = MARGIN + taken + 16. + wide <= end;
                let (end, y) = if is_beside { (end, y) } else { (w - MARGIN, y + 9.) };
                page.text_end(end, y, &words, wide + 2., SMALL, None);
            }
            super::PageOf { marks: page.marks, spots: page.spots, scale, used: used * scale }
        })
        .collect();
    Sheet { pages: made, before: lay.over, groups: lay.groups, size: paper }
}
