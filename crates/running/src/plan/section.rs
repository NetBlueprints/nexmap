//! The first direction: a cut through the building. People are at the top, machines stand
//! below with what runs on them, and everything stands on its power and its line.

use std::{collections::HashMap, sync::Arc};

use super::design::{Design, Is};

/// What a place in the drawing shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    People,
    /// The frame round a machine and all that runs on it.
    Case,
    /// The machine itself, at the foot of its frame.
    Foot,
    /// A machine with nothing on it, by itself.
    Alone,
    /// The name of something others run on, so deep in the machine.
    Host(u8),
    Row(u8),
    /// Power or a line, along the ground.
    Beam,
    /// The heading of a column, in the other direction.
    Head,
}

#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub thing: usize,
    pub part: Part,
    /// Left, top, width and height.
    pub at: [f32; 4],
}

/// A machine's cord to a beam, or its end.
#[derive(Clone, Copy, Debug)]
pub struct Leg {
    pub machine: usize,
    pub beam: usize,
    pub x: f32,
    pub from: f32,
    pub to: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub spots: Vec<Spot>,
    pub legs: Vec<Leg>,
    /// Names of places or columns, with their left end and the line under them.
    pub titles: Vec<(Arc<str>, [f32; 2], f32)>,
    /// What runs in a host, joined to it at the left: x, from and to.
    pub guides: Vec<(usize, f32, f32, f32)>,
    /// Lines between columns of one machine.
    pub rules: Vec<[f32; 4]>,
    /// Lines that are always there, by the things they join. Only the other direction has them.
    pub joins: Vec<(usize, usize)>,
    pub size: (f32, f32),
}

impl Sheet {
    /// Where a thing is: the place that names it.
    pub fn find(&self, thing: usize) -> Option<&Spot> {
        self.spots.iter().find(|s| s.thing == thing && s.part != Part::Case && s.part != Part::Head)
    }
}

pub const WIDE: f32 = 188.;
pub const ROW: f32 = 24.;
pub const HOST: f32 = 28.;
pub const FOOT: f32 = 60.;
pub const ALONE: f32 = 92.;
const PAD: f32 = 7.;
const GAP: f32 = 18.;
const BEAM: f32 = 26.;
/// Room at the left for the names of the beams, where what stands there is too narrow for them.
const EDGE: f32 = 84.;

/// Room at the left for the longest name of a beam, with how long a battery lasts.
fn edge(design: &Design) -> f32 {
    let long = design.things.iter().filter_map(|t| match t.is {
        Is::Power(lasts) => Some((t, if lasts.is_some_and(f32::is_finite) { 46. } else { 0. })),
        Is::Line => Some((t, 0.)),
        _ => None,
    });
    long.map(|(t, more)| (t.name.chars().count() as f32 * 6.4).min(84.) + more).fold(EDGE, f32::max)
}
/// From people to the first machines, and from a bank to the next.
const PEOPLE: f32 = 68.;
const APART: f32 = 24.;

struct Line {
    thing: usize,
    deep: u8,
    host: bool,
}

struct Block {
    lines: Vec<Line>,
    /// Columns it is wide.
    span: usize,
    height: f32,
}

struct Case {
    machine: usize,
    place: usize,
    columns: usize,
    height: f32,
    blocks: Vec<(usize, f32, Block)>,
}

impl Case {
    fn wide(&self) -> f32 {
        if self.columns == 0 { ALONE } else { self.columns as f32 * WIDE + PAD * 2. }
    }
}

fn lines(design: &Design, at: usize, deep: u8, out: &mut Vec<Line>) {
    let own = design.children(at);
    // What runs directly comes before what runs in something else.
    let direct = own.iter().filter(|i| design.things[**i].is != Is::Host);
    out.extend(direct.map(|i| Line { thing: *i, deep, host: false }));
    for host in own.iter().filter(|i| design.things[**i].is == Is::Host) {
        out.push(Line { thing: *host, deep, host: true });
        // However deep it goes, it is there. Only the steps to the right come to an end.
        if out.len() <= design.things.len() {
            lines_below(design, *host, deep, out);
        }
    }
}

fn lines_below(design: &Design, host: usize, deep: u8, out: &mut Vec<Line>) {
    const DEEPEST: u8 = 6;
    if deep < DEEPEST {
        lines(design, host, deep + 1, out);
        return;
    }
    // Without calling itself, as a file may nest as deep as it likes.
    let mut next: Vec<usize> = design.children(host).iter().rev().copied().collect();
    while let Some(at) = next.pop() {
        out.push(Line { thing: at, deep, host: design.things[at].is == Is::Host });
        next.extend(design.children(at).iter().rev());
    }
}

const fn tall(line: &Line) -> f32 {
    if line.host { HOST } else { ROW }
}

fn block(lines: Vec<Line>, cap: f32) -> Block {
    let all: f32 = lines.iter().map(tall).sum();
    let head = lines.first().filter(|l| l.host).map_or(0., tall);
    let span = ((all - head) / (cap - head).max(ROW)).ceil().clamp(1., 6.) as usize;
    let height = if span == 1 { all } else { head + ((all - head) / span as f32 / ROW).ceil() * ROW + 4. };
    Block { lines, span, height: height + 10. }
}

fn case(design: &Design, machine: usize, cap: f32) -> Case {
    let own = design.children(machine);
    let place = design.things[machine].place;
    let mut blocks = Vec::new();
    let direct: Vec<Line> = own
        .iter()
        .filter(|i| design.things[**i].is != Is::Host)
        .map(|i| Line { thing: *i, deep: 0, host: false })
        .collect();
    if !direct.is_empty() {
        blocks.push(block(direct, cap));
    }
    for host in own.iter().filter(|i| design.things[**i].is == Is::Host) {
        let mut all = vec![Line { thing: *host, deep: 0, host: true }];
        lines(design, *host, 1, &mut all);
        blocks.push(block(all, cap));
    }
    if blocks.is_empty() {
        return Case { machine, place, columns: 0, height: 0., blocks: Vec::new() };
    }
    let widest = blocks.iter().map(|b| b.span).max().unwrap_or(1);
    let sum: f32 = blocks.iter().map(|b| b.height * b.span as f32).sum();
    let all: usize = blocks.iter().map(|b| b.span).sum();
    let mut columns = widest.max((sum / cap).ceil() as usize).min(all).max(1);
    // The widest first, each where there is most room, and one more column if that is too tall.
    // Those of about one height stay in their own order, so that little moves when something is added.
    let mut order: Vec<usize> = (0..blocks.len()).collect();
    order.sort_by_key(|i| (std::cmp::Reverse((blocks[*i].span, (blocks[*i].height / 60.) as usize)), *i));
    let (placed, height) = loop {
        let mut tops = vec![0f32; columns];
        let mut placed = vec![(0usize, 0f32); blocks.len()];
        for i in &order {
            let span = blocks[*i].span;
            let level = |c: usize| tops[c..c + span].iter().copied().fold(0., f32::max);
            let best = (0..=columns - span).min_by(|a, b| level(*a).total_cmp(&level(*b))).unwrap_or(0);
            let at = level(best);
            placed[*i] = (best, at);
            tops[best..best + span].iter_mut().for_each(|t| *t = at + blocks[*i].height);
        }
        let height = tops.iter().copied().fold(0., f32::max);
        if height <= cap || columns >= all {
            break (placed, height);
        }
        columns += 1;
    };
    let blocks = blocks.into_iter().zip(placed).map(|(b, (c, y))| (c, y, b)).collect();
    Case { machine, place, columns, height, blocks }
}

/// A row of machines on the same beams, by their place among all.
struct Bank {
    cases: Vec<usize>,
    /// Supplies and lines that nothing hangs on yet. They would be nowhere to be seen.
    loose: Vec<usize>,
    wide: f32,
}

/// Lays a design out for a page of these proportions, as large as it will go there.
pub fn lay(design: &Design, page: (f32, f32)) -> Sheet {
    let machines: Vec<usize> =
        (0..design.things.len()).filter(|i| matches!(design.things[*i].is, Is::Machine(_))).collect();
    lay_some(design, page, &machines, true)
}

/// The same for some of the machines, for a page of their own, with the people or without.
pub fn lay_some(design: &Design, page: (f32, f32), machines: &[usize], with_people: bool) -> Sheet {
    let supplies = |i: &usize| matches!(design.things[*i].is, Is::Power(Some(_)) | Is::Line);
    let used = |i: &usize| design.things.iter().any(|t| t.feeds.contains(i));
    let loose: Vec<usize> = if with_people {
        (0..design.things.len()).filter(|i| supplies(i) && !used(i)).collect()
    } else {
        Vec::new()
    };
    let mut best: Option<(f32, usize, Vec<Bank>)> = None;
    let mut all: Vec<Vec<Case>> = Vec::new();
    for cap in [150., 210., 270., 330., 400., 480., 600., 800.] {
        all.push(machines.iter().map(|m| case(design, *m, cap)).collect());
        let at = all.len() - 1;
        let cases = &all[at];
        for tight in [false, true] {
            let groups = groups(cases, tight);
            for wide in [0.7, 0.85, 1., 1.2, 1.45, 1.8, 2.2, 2.8, 3.6, 4.6, 6., 8., 10.] {
                let mut banks = banks(design, cases, &groups, wide * page.0, tight);
                if banks.is_empty() && !loose.is_empty() {
                    banks.push(Bank { cases: Vec::new(), loose: Vec::new(), wide: edge(design) });
                }
                if let Some(last) = banks.last_mut() {
                    last.loose.clone_from(&loose);
                }
                let (size, titles) = measure(design, cases, &banks, with_people);
                let scale = (page.0 / size.0.max(1.)).min(page.1 / size.1.max(1.));
                // A place in pieces has to be worth it.
                let pieces = titles.saturating_sub(design.places.len()) as f32;
                let worth = scale * 0.965f32.powf(pieces.min(400.)) * if tight { 0.98 } else { 1. };
                if best.as_ref().is_none_or(|b| worth > b.0 * 1.001) {
                    best = Some((worth, at, banks));
                }
            }
        }
    }
    best.map(|(_, at, banks)| draw(design, &all[at], &banks, with_people)).unwrap_or_default()
}

/// The order of places: those where something runs come before those with other gear only.
fn ranks(cases: &[Case]) -> HashMap<usize, usize> {
    let mut places: Vec<(bool, usize)> = Vec::new();
    for case in cases {
        match places.iter_mut().find(|(_, place)| *place == case.place) {
            Some((bare, _)) => *bare &= case.columns == 0,
            None => places.push((case.columns == 0, case.place)),
        }
    }
    places.sort_unstable();
    places.into_iter().enumerate().map(|(rank, (_, place))| (place, rank)).collect()
}

/// The machines in the order they are put into banks. The gear of one place that carries
/// nothing stays together.
fn groups(cases: &[Case], tight: bool) -> Vec<Vec<usize>> {
    let ranks = ranks(cases);
    let rank = |c: &Case| ranks.get(&c.place).copied().unwrap_or(usize::MAX);
    let mut order: Vec<usize> = (0..cases.len()).collect();
    order.sort_by(|a, b| {
        let (a, b) = (&cases[*a], &cases[*b]);
        let bare = |c: &Case| c.columns == 0;
        if !tight {
            let key = |c: &Case| (rank(c), bare(c), c.machine);
            return key(a).cmp(&key(b));
        }
        let steps = |c: &Case| (c.height / 60.) as usize;
        let rest = |c: &Case| (rank(c), c.machine);
        bare(a).cmp(&bare(b)).then(steps(b).cmp(&steps(a))).then(rest(a).cmp(&rest(b)))
    });
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for at in order {
        let case = &cases[at];
        match groups.last_mut() {
            Some(last)
                if case.columns == 0
                    && last.len() < 10
                    && cases[last[0]].columns == 0
                    && cases[last[0]].place == case.place =>
            {
                last.push(at);
            }
            _ => groups.push(vec![at]),
        }
    }
    groups
}

/// The tall ones go first, and each into the first bank with room for it, so that little of
/// the page is left empty.
fn banks(design: &Design, cases: &[Case], groups: &[Vec<usize>], wrap: f32, tight: bool) -> Vec<Bank> {
    let mut banks: Vec<Bank> = Vec::new();
    for group in groups {
        let wide: f32 = group.iter().map(|c| cases[*c].wide() + GAP).sum();
        let last = banks.len().saturating_sub(1);
        let fit = banks.iter().enumerate().position(|(i, b)| (tight || i == last) && b.wide + wide <= wrap);
        let bank = fit.unwrap_or_else(|| {
            let edge = if cases[group[0]].columns == 0 { edge(design) } else { 0. };
            banks.push(Bank { cases: Vec::new(), loose: Vec::new(), wide: edge });
            banks.len() - 1
        });
        banks[bank].wide += wide;
        banks[bank].cases.extend(group);
    }
    let ranks = ranks(cases);
    let rank = |c: usize| ranks.get(&cases[c].place).copied().unwrap_or(usize::MAX);
    for bank in &mut banks {
        // Places stay together, with the machines that carry nothing at their end. What stands
        // first has room for the names of the beams under it.
        let key = |c: &usize| (rank(*c), cases[*c].columns == 0, cases[*c].machine);
        bank.cases.sort_by_key(key);
        if bank.cases.first().is_some_and(|c| cases[*c].columns == 0)
            && let Some(first) = bank.cases.iter().find(|c| cases[**c].columns > 0)
        {
            let place = cases[*first].place;
            bank.cases.sort_by_key(|c| (cases[*c].place != place, key(c)));
        }
    }
    banks
}

/// What a bank stands on: power first, then lines.
fn beams(design: &Design, cases: &[Case], bank: &Bank) -> Vec<usize> {
    let feeds = bank.cases.iter().flat_map(|c| &design.things[cases[*c].machine].feeds);
    let mut beams: Vec<usize> = feeds.chain(&bank.loose).copied().collect();
    beams.sort_unstable_by_key(|i| (design.things[*i].is == Is::Line, *i));
    beams.dedup();
    beams
}

fn top_of(design: &Design, with_people: bool) -> f32 {
    if with_people && design.things.iter().any(|t| matches!(t.is, Is::People(_))) { PEOPLE } else { 0. }
}

fn tallest(cases: &[Case], bank: &Bank) -> f32 {
    bank.cases.iter().map(|c| cases[*c].height).fold(22., f32::max)
}

/// How large it comes out, and how many names of places it takes, without drawing it.
fn measure(design: &Design, cases: &[Case], banks: &[Bank], with_people: bool) -> ((f32, f32), usize) {
    let (mut y, mut right, mut titles) = (top_of(design, with_people), 0f32, 0);
    for bank in banks {
        let feet = beams(design, cases, bank).len() as f32 * BEAM;
        y += 26. + tallest(cases, bank) + PAD + FOOT + 20. + feet + APART;
        right = right.max(bank.wide - GAP);
        let mut last = None;
        for case in &bank.cases {
            titles += usize::from(last.replace(cases[*case].place) != Some(cases[*case].place));
        }
    }
    ((right, y - APART), titles)
}

fn draw(design: &Design, cases: &[Case], banks: &[Bank], with_people: bool) -> Sheet {
    let mut sheet = Sheet::default();
    let people: Vec<usize> = (0..design.things.len())
        .filter(|i| with_people && matches!(design.things[*i].is, Is::People(_)))
        .collect();
    let (mut y, mut right) = (top_of(design, with_people), 0f32);
    for bank in banks {
        let tallest = tallest(cases, bank);
        let ground = y + 26. + tallest + PAD + FOOT;
        let beams = beams(design, cases, bank);
        let level = |beam: usize| {
            let nth = beams.iter().position(|b| *b == beam).unwrap_or(0);
            ground + 20. + nth as f32 * BEAM
        };
        let narrow = bank.cases.first().is_some_and(|c| cases[*c].columns == 0);
        let (mut x, mut last_place) = (if narrow { edge(design) } else { 0. }, None);
        let mut ends: Vec<(usize, f32)> = beams
            .iter()
            .map(|b| (*b, if bank.loose.contains(b) { edge(design) + 60. } else { 0. }))
            .collect();
        for case in bank.cases.iter().map(|c| &cases[*c]) {
            let wide = case.wide();
            if last_place != Some(case.place) {
                last_place = Some(case.place);
                let top = ground - FOOT - tallest - PAD - 16.;
                let title = design.places.get(case.place).cloned().unwrap_or_default();
                sheet.titles.push((title, [x, top], 0.));
            }
            let thing = case.machine;
            if case.columns == 0 {
                let at = [x, ground - FOOT - 22., wide, FOOT + 22.];
                sheet.spots.push(Spot { thing, part: Part::Alone, at });
            } else {
                let top = ground - FOOT - case.height - PAD;
                sheet.spots.push(Spot { thing, part: Part::Case, at: [x, top, wide, ground - top] });
                sheet.spots.push(Spot { thing, part: Part::Foot, at: [x, ground - FOOT, wide, FOOT] });
                for (column, from, block) in &case.blocks {
                    let (left, top) = (x + PAD + *column as f32 * WIDE, top + PAD + from);
                    lines_of(block, left, top, &mut sheet);
                }
                for column in 1..case.columns {
                    // Only where no block lies across it.
                    let at = x + PAD + column as f32 * WIDE;
                    let mut open = vec![(top + PAD, ground - FOOT - PAD)];
                    for (first, from, block) in &case.blocks {
                        if *first < column && first + block.span > column {
                            let (a, b) = (top + PAD + from, top + PAD + from + block.height);
                            open = open
                                .into_iter()
                                .flat_map(|(lo, hi)| [(lo, hi.min(a)), (lo.max(b), hi)])
                                .filter(|(lo, hi)| hi - lo > 8.)
                                .collect();
                        }
                    }
                    sheet.rules.extend(open.into_iter().map(|(lo, hi)| [at, lo, at, hi]));
                }
            }
            let own = &design.things[thing].feeds;
            for (n, beam) in own.iter().enumerate() {
                // Under a wide frame at its right, clear of the names of the beams.
                let at = if case.columns == 0 {
                    x + wide / 2. + (n as f32 - (own.len() - 1) as f32 / 2.) * 16.
                } else {
                    x + wide - 22. - (own.len() - 1 - n) as f32 * 16.
                };
                sheet.legs.push(Leg { machine: thing, beam: *beam, x: at, from: ground, to: level(*beam) });
                ends.iter_mut().filter(|e| e.0 == *beam).for_each(|e| e.1 = e.1.max(at));
            }
            x += wide + GAP;
        }
        for (beam, end) in ends {
            sheet.spots.push(Spot {
                thing: beam,
                part: Part::Beam,
                at: [0., level(beam) - 12., end + 10., 24.],
            });
        }
        right = right.max(x - GAP);
        y = ground + 20. + beams.len() as f32 * BEAM + APART;
    }
    y = persons(&people, right, y, &mut sheet);
    sheet.size = (right.max(PERSON), (y - APART).max(1.));
    sheet
}

/// The least room for the name of a team.
const PERSON: f32 = 150.;

/// The people along the top, in rows when there are many. Returns where the drawing ends.
fn persons(people: &[usize], right: f32, y: f32, sheet: &mut Sheet) -> f32 {
    if people.is_empty() {
        return y;
    }
    let right = right.max(PERSON);
    let across = (((right + 14.) / PERSON) as usize).clamp(1, people.len());
    let each = ((right + 14.) / across as f32).min(230.);
    let rows = people.len().div_ceil(across);
    let more = (rows - 1) as f32 * 48.;
    if more > 0. {
        let lower = |at: &mut f32| *at += more;
        sheet.spots.iter_mut().for_each(|s| lower(&mut s.at[1]));
        sheet.legs.iter_mut().for_each(|l| {
            lower(&mut l.from);
            lower(&mut l.to);
        });
        sheet.titles.iter_mut().for_each(|t| lower(&mut t.1[1]));
        sheet.guides.iter_mut().for_each(|g| {
            lower(&mut g.2);
            lower(&mut g.3);
        });
        sheet.rules.iter_mut().for_each(|r| {
            lower(&mut r[1]);
            lower(&mut r[3]);
        });
    }
    for (i, thing) in people.iter().enumerate() {
        let (column, row) = (i % across, i / across);
        sheet.spots.push(Spot {
            thing: *thing,
            part: Part::People,
            at: [column as f32 * each, row as f32 * 48., each - 14., 40.],
        });
    }
    if sheet.titles.is_empty() { y.max(PEOPLE + APART) + more } else { y + more }
}

fn lines_of(block: &Block, left: f32, top: f32, sheet: &mut Sheet) {
    let mut lines = block.lines.iter().peekable();
    let mut y = top;
    if let Some(head) = lines.next_if(|l| l.host) {
        let at = [left, y, WIDE * block.span as f32, HOST];
        sheet.spots.push(Spot { thing: head.thing, part: Part::Host(head.deep), at });
        y += HOST;
    }
    let (start, bottom) = (y, top + block.height - 9.);
    let mut x = left;
    // Joins from a host down to the last thing in it, within one column.
    let mut open: Vec<(usize, u8, f32)> =
        block.lines.first().filter(|l| l.host).map(|l| (l.thing, l.deep, y)).into_iter().collect();
    let shut = |open: &mut Vec<(usize, u8, f32)>, deep: u8, x: f32, y: f32, sheet: &mut Sheet| {
        while let Some((host, own, from)) = open.pop_if(|o| o.1 >= deep) {
            sheet.guides.push((host, x + 15. + f32::from(own) * 13., from, y));
        }
    };
    for line in lines {
        let tall = tall(line);
        if y + tall > bottom + 1. && block.span > 1 {
            let held = open.clone();
            shut(&mut open, 0, x, y, sheet);
            (x, y) = (x + WIDE, start);
            open = held.into_iter().map(|(h, d, _)| (h, d, start)).collect();
        }
        shut(&mut open, line.deep, x, y, sheet);
        let part = if line.host { Part::Host(line.deep) } else { Part::Row(line.deep) };
        sheet.spots.push(Spot { thing: line.thing, part, at: [x, y, WIDE, tall] });
        y += tall;
        if line.host {
            open.push((line.thing, line.deep, y));
        }
    }
    shut(&mut open, 0, x, y, sheet);
}
