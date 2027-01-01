//! What is said of the plan in the documentation and in the spreadsheet, line by line, against the
//! fields of the design and against the calculation of the file above.

use std::collections::BTreeMap;

use nexmap_export::{Stamp, document::outline, services};
use nexmap_running::plan::purpose_of;

use super::*;

type Rows = Vec<Vec<String>>;

/// A table with its titles, and what stands above it.
#[derive(Default)]
struct Told {
    titles: Vec<String>,
    rows: Rows,
    words: String,
}

impl Told {
    fn column(&self, is: impl Fn(&str) -> bool) -> Option<usize> {
        self.titles.iter().position(|t| is(&t.to_lowercase()))
    }
}

/// Every table of the part about what runs, by its title.
fn tables(doc: &Document) -> BTreeMap<String, Told> {
    let all = outline(doc, Stamp::from("2026-01-02"));
    let mut out = BTreeMap::new();
    let Some(mut section) = all.sections.into_iter().find(|s| s.title == "What runs here") else {
        return out;
    };
    let below = std::mem::take(&mut section.sections);
    for own in std::iter::once(section).chain(below) {
        let words = [vec![own.intro], own.paragraphs, own.bullets].concat().join("\n");
        let (titles, rows) = own.table.map(|t| (t.columns, t.rows)).unwrap_or_default();
        out.insert(own.title, Told { titles, rows, words });
    }
    out
}

/// The rows of a spreadsheet, the titles first.
fn cells(text: &str) -> Rows {
    let (mut out, mut row, mut cell, mut quoted) = (Rows::new(), Vec::new(), String::new(), false);
    let mut all = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = all.next() {
        match c {
            '"' if quoted && all.peek() == Some(&'"') => cell.push(all.next().unwrap()),
            '"' => quoted = !quoted,
            ',' if !quoted => row.push(std::mem::take(&mut cell)),
            '\r' if !quoted => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                out.push(std::mem::take(&mut row));
            }
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        out.push(row);
    }
    out
}

/// Whether a cell says just these things, each in one of its ways, and nothing else. What may be
/// there too is `also`. Returns what is missing, or what is too much.
fn spells(cell: &str, all: &[Vec<String>], also: &[Vec<String>]) -> Result<(), String> {
    let mut left = cell.to_owned();
    let mut todo: Vec<(&Vec<String>, bool)> =
        all.iter().map(|a| (a, true)).chain(also.iter().map(|a| (a, false))).collect();
    // The longest first, as a name may be a part of another.
    todo.sort_by_key(|(ways, _)| std::cmp::Reverse(ways.iter().map(String::len).max()));
    for (ways, must) in todo {
        let whole = |from: usize, to: usize, left: &str| {
            let is_end = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
            is_end(left[..from].chars().next_back()) && is_end(left[to..].chars().next())
        };
        let found = ways.iter().find_map(|w| {
            left.match_indices(w.as_str())
                .map(|(at, w)| (at, at + w.len()))
                .find(|(from, to)| whole(*from, *to, &left))
        });
        match found {
            Some((from, to)) => left.replace_range(from..to, "\u{1}"),
            None if must => return Err(format!("{} is missing", ways[0])),
            None => {}
        }
    }
    let rest = left.replace('\u{1}', "").replace(" and ", " ");
    match rest.chars().all(|c| " ,;.|".contains(c)) {
        true => Ok(()),
        false => Err(format!("too much: {rest:?}")),
    }
}

/// A name for each thing, as people know them.
struct Say<'a>(&'a Document);

impl Say<'_> {
    fn name(&self, t: &Target) -> String {
        if t.kind == TargetKind::Internet {
            return "The internet".into();
        }
        if let Some(s) = t.service_id().and_then(|s| self.0.services.get(s.as_str())) {
            return self.service(s);
        }
        let device = t.device_id().and_then(|d| self.0.devices.get(d.as_str()));
        device.map(|d| d.name.clone()).unwrap_or_default()
    }

    fn service(&self, s: &Service) -> String {
        let alike = self.0.services.iter().filter(|o| o.name == s.name).count() > 1;
        match s.runs_on.first() {
            Some(on) if alike => format!("{} on {}", s.name, self.bare(on)),
            _ => s.name.clone(),
        }
    }

    fn bare(&self, t: &Target) -> String {
        match t.service_id().and_then(|s| self.0.services.get(s.as_str())) {
            Some(s) => s.name.clone(),
            None => self.name(t),
        }
    }

    fn place(&self, s: &Service) -> String {
        let mut out: Vec<String> = Vec::new();
        let mut at = s.runs_on.first();
        while let Some(on) = at.filter(|_| out.len() < 40) {
            out.insert(0, self.bare(on));
            at =
                on.service_id().and_then(|s| self.0.services.get(s.as_str())).and_then(|s| s.runs_on.first());
        }
        out.join(" › ")
    }
}

/// Something of everything that can be written down.
fn dress(doc: &mut Document, dice: &mut Dice) {
    let people: Vec<Id> = doc.people.iter().map(|p| p.id.clone()).collect();
    let services: Vec<Id> = doc.services.iter().map(|p| p.id.clone()).collect();
    let mut machines: Vec<Target> = doc.devices.iter().map(|d| Target::device(d.id.clone())).collect();
    let devices = machines.clone();
    for id in &services {
        doc.services.update(id.as_str(), |s| {
            let mut some = |words: &str| dice.one_in(3).then(|| format!("{words} of {}", s.id.as_str()));
            (s.data, s.backup, s.start) = (some("data"), some("backup"), some("start"));
            (s.notes, s.network) = (some("a | bar, a \"quote\"\nand a line"), some("network"));
            (s.address, s.public_name) = (some("address"), some("public"));
            if dice.one_in(4) {
                s.name = "Twin".into();
                // Two of them on one machine cannot be told apart by anybody.
                s.runs_on = machines.pop().into_iter().collect();
            }
            if dice.one_in(3) {
                s.ports = vec![
                    ServicePort::new(80, Protocol::Tcp),
                    ServicePort { to: Some(5010), ..ServicePort::new(5000, Protocol::Udp) },
                ];
            }
            // A third place to move to.
            let more = dice.pick(&devices);
            if s.runs_on.len() > 1 && dice.one_in(2) && !s.runs_on.iter().any(|t| t.id == more.id) {
                s.runs_on.push(more);
            }
            if !people.is_empty() && dice.one_in(3) {
                s.keepers = vec![dice.pick(&people)];
            }
            if dice.one_in(3) {
                s.backup_to = s.data_on.clone();
            }
        });
    }
}

#[derive(Default)]
struct Found(BTreeMap<String, (usize, String)>);

impl Found {
    fn say(&mut self, what: impl Into<String>, shown: impl FnOnce() -> String) {
        let own = self.0.entry(what.into()).or_insert_with(|| (0, shown()));
        own.0 += 1;
    }
}

/// How a need may be told, once what fills it is there or is not.
fn ways(say: &Say, n: &Need) -> Vec<String> {
    let all: Vec<String> = n.any_of.iter().map(|t| say.name(t)).collect();
    let names = all.join(", ");
    // All of them: "a, b and c".
    if let Some((last, before)) = all.split_last().filter(|(_, b)| !b.is_empty())
        && n.at_least.unwrap_or(1) as usize >= all.len()
    {
        return vec![format!("{} and {last}", before.join(", "))];
    }
    match (n.any_of.len(), n.at_least.unwrap_or(1).min(n.any_of.len() as u32)) {
        (0, _) => vec![format!("{} (missing)", purpose_of(n, say.0))],
        (_, 2) => vec![format!("two of {names}"), format!("Two of {names}"), format!("2 of {names}")],
        (_, least) if least > 1 => vec![format!("{least} of {names}")],
        _ => vec![n.any_of.iter().map(|t| say.name(t)).collect::<Vec<_>>().join(" or ")],
    }
}

/// What a service needs, and behind "Goes on without", or in a cell of its own, what it can miss.
/// Needs that were only proposed are nowhere.
fn needs(say: &Say, s: &Service, cell: &str, own: Option<&str>, at: &str, found: &mut Found) {
    let of = |optional: bool| -> Vec<Vec<String>> {
        let all = s.needs.iter().filter(|n| n.suggested != Some(true));
        all.filter(|n| n.is_optional() == optional).map(|n| ways(say, n)).collect()
    };
    let (hard, soft) = match cell.split_once("oes on without ") {
        Some((hard, soft)) => (hard.trim_end_matches(['G', 'g']), soft),
        None => (cell, own.unwrap_or_default()),
    };
    if let Err(why) = spells(hard, &of(false), &[]) {
        found.say(format!("{at}: what it needs"), || format!("{why}: {} {cell:?}", s.name));
    }
    if let Err(why) = spells(soft, &of(true), &[]) {
        found.say(format!("{at}: what it goes on without"), || format!("{why}: {} {cell:?}", s.name));
    }
}

/// Where a service can move to: every host after the first, with the first or without it.
fn moves(say: &Say, s: &Service, cell: &str) -> Result<(), String> {
    let hosts: Vec<Vec<String>> = s.runs_on.iter().map(|t| vec![say.name(t), say.bare(t)]).collect();
    match hosts.as_slice() {
        [first, rest @ ..] if !rest.is_empty() => spells(cell, rest, std::slice::from_ref(first)),
        _ => spells(cell, &[], &hosts),
    }
}

/// The fields of the design, each where the paper has it.
fn fields(doc: &Document, found: &mut Found) -> usize {
    if doc.services.is_empty() {
        return 0;
    }
    let (say, all) = (Say(doc), tables(doc));
    let empty = Vec::new();
    let of = |title: &str| all.get(title).map_or(&empty, |t| &t.rows);
    let own = |t: &Option<String>| t.clone().unwrap_or_default();
    let mut lines = 0;
    let rows = of("What runs here");
    assert_eq!(rows.len(), doc.services.len());
    for (s, row) in doc.services.iter().zip(rows) {
        lines += 1;
        needs(&say, s, &row[5], None, "documentation", found);
        if row[0] != s.name || row[2] != say.place(s) {
            found.say("name or place", || format!("{row:?} | {}", say.place(s)));
        }
        if s.runs_on.len() > 1 {
            let row = of("What can move").iter().find(|r| r[0] == say.service(s));
            let said = row.map(|r| r[2].clone()).ok_or("no line".to_owned());
            if row.is_some_and(|r| r[1] != say.place(s)) {
                found.say("documentation: from where it moves", || format!("{row:?} | {}", say.place(s)));
            }
            if let Err(why) = said.and_then(|cell| moves(&say, s, &cell)) {
                found.say("documentation: where it moves to", || format!("{why}: {} {row:?}", s.name));
            }
        }
        let ports = if s.ports.is_empty() { "" } else { "80, 5000-5010/udp" };
        if row[4] != ports {
            found.say("ports", || row[4].clone());
        }
        let keepers: Vec<String> =
            s.keepers.iter().filter_map(|k| doc.people.get(k.as_str())).map(|p| p.name.clone()).collect();
        if row[6] != keepers.join(", ") {
            found.say("keepers", || row[6].clone());
        }
        if s.address.is_some() && row[3] != own(&s.address) {
            found.say("address", || row[3].clone());
        }
        let is_own = |r: &&Vec<String>| {
            let start = s.start.as_ref().or(s.notes.as_ref()).or(s.backup.as_ref()).or(s.data.as_ref());
            r[0] == say.service(s) && start.is_none_or(|t| r.iter().any(|c| c.contains(t.as_str())))
        };
        let care = of("Looking after it").iter().find(is_own);
        let text = care.map(|r| r.join("\n")).unwrap_or_default();
        for word in [&s.data, &s.backup, &s.start, &s.notes].into_iter().flatten() {
            if !text.contains(word.as_str()) {
                found.say("care", || format!("{word} | {care:?}"));
            }
        }
        for t in s.data_on.iter().chain(&s.backup_to) {
            if !text.contains(&say.name(t)) {
                found.say("data on, backup to", || format!("{} | {care:?}", say.name(t)));
            }
        }
        if s.reach.is_some() || s.public_name.is_some() {
            let through = s.through_id.as_ref().and_then(|t| doc.services.get(t.as_str()));
            let through = through.map(|t| say.service(t)).unwrap_or_default();
            let from = if s.reach == Some(Reach::Open) { "The internet" } else { "Not written down" };
            let want = vec![say.service(s), own(&s.public_name), from.to_owned(), through];
            if !of("What can be reached").contains(&want) {
                found.say("reached", || format!("{want:?}"));
            }
        }
    }
    let movers = doc.services.iter().filter(|s| s.runs_on.len() > 1).count();
    if of("What can move").len() > movers {
        found.say("documentation: too much can move", || format!("{:?}", of("What can move")));
    }
    let who = all.get("Who uses it");
    let column = |title: &str| who.and_then(|t| t.column(|own| own == title));
    let (uses, lacks) = (column("uses"), column("needs, and is not here"));
    for p in doc.people.iter() {
        lines += 1;
        let row = of("Who uses it").iter().find(|r| r[0] == p.name);
        let gaps = |optional: bool| -> Vec<Vec<String>> {
            let open = p.needs.iter().filter(|n| n.any_of.is_empty() && n.is_optional() == optional);
            open.map(|n| vec![purpose_of(n, doc)]).collect()
        };
        let said = row.and_then(|r| Some(r[lacks?].as_str())).unwrap_or_default();
        if let Err(why) = spells(said, &gaps(false), &gaps(true)) {
            found.say("documentation: what a person lacks", || format!("{why}: {} {row:?}", p.name));
        }
        for t in p.needs.iter().flat_map(|n| &n.any_of) {
            if !row.is_some_and(|r| r[uses.unwrap_or(2)].split(", ").any(|n| n == say.name(t))) {
                found.say("uses", || format!("{} | {row:?}", say.name(t)));
            }
        }
    }
    // The spreadsheet has the same.
    let sheet = String::from_utf8(services::table(doc).bytes).unwrap();
    let mut rows = cells(&sheet);
    let table = Told { titles: rows.remove(0), rows, words: String::new() };
    assert_eq!(table.rows.len(), doc.services.len());
    let hard = table.column(|t| t == "needs").unwrap();
    let soft = table.column(|t| t.contains("without") || t.contains("optional") || t == "better_with");
    let to = table.column(|t| t.contains("move"));
    for (s, row) in doc.services.iter().zip(&table.rows) {
        needs(&say, s, &row[hard], soft.map(|c| row[c].as_str()), "spreadsheet", found);
        let cell = to.map(|c| row[c].as_str()).unwrap_or_default();
        if let Err(why) = moves(&say, s, cell) {
            found.say("spreadsheet: where it moves to", || format!("{why}: {} {cell:?}", s.name));
        }
        for word in [&s.data, &s.backup, &s.start, &s.network, &s.address].into_iter().flatten() {
            if !sheet.contains(word.as_str()) {
                found.say("not in the spreadsheet", || word.clone());
            }
        }
    }
    lines
}

/// What stops in a power cut, all of it, and nothing before what it needs.
fn power(p: &Plan, doc: &Document, found: &mut Found) -> usize {
    let truth = truth(p, &Broken { mains: true, ..Broken::default() });
    let all = tables(doc);
    let Some(Told { rows, words, .. }) = all.get("After a power cut") else {
        let stops = |e: &&End| matches!(e, End::Stops(_) | End::Later);
        let count = truth.svc.iter().filter(stops).count();
        if count > 1 {
            found.say("no order at all, though things stop", || format!("{count}\n{}", tell(p)));
        }
        return 0;
    };
    let at = |name: &str| rows.iter().position(|r| r[1] == name);
    let line = |kind: &str, i: usize| at(&format!("{kind}{i}"));
    for (kind, ends) in [("d", &truth.dev), ("s", &truth.svc)] {
        for (i, end) in ends.iter().enumerate() {
            let power = kind == "d" && matches!(p.devs[i].kind, DeviceType::Ups | DeviceType::Isp);
            let person = kind == "d" && matches!(p.devs[i].kind, DeviceType::EndUser);
            let there = line(kind, i).is_some();
            let should = matches!(end, End::Stops(_) | End::Later);
            if there != should && !power && !person && *end != End::NotKnown {
                let which = if there { "too much" } else { "missing" };
                found.say(format!("after a power cut: {which} ({kind})"), || {
                    format!("{kind}{i} {end:?} {rows:?}\n{}", tell(p))
                });
            }
        }
    }
    // Only what has one answer: a need of one thing, and the first host if it is the only one.
    for (i, s) in p.svcs.iter().enumerate() {
        let Some(own) = line("s", i) else { continue };
        let one: Vec<To> = s
            .needs
            .iter()
            .filter(|w| !w.optional && w.any.len() == 1)
            .flat_map(|w| w.any.clone())
            .chain(s.hosts.iter().copied().filter(|_| s.hosts.len() == 1))
            .chain(s.data.iter().copied())
            .collect();
        for to in one {
            let first = match to {
                To::Dev(d) => line("d", d),
                To::Svc(s) => line("s", s),
                To::Net => None,
            };
            if first.is_some_and(|f| f > own) {
                let back = matches!(to, To::Svc(t) if reaches(p, t, i));
                if back && words.contains("need each other") {
                    continue;
                }
                let what = if back { "a circle that is not named" } else { "before what it needs" };
                found.say(format!("after a power cut: {what}"), || {
                    format!("s{i} before {to:?}: {rows:?}\n{}", tell(p))
                });
            }
        }
    }
    rows.len()
}

/// Whether one service hangs on another in any way.
fn reaches(p: &Plan, from: usize, to: usize) -> bool {
    let (mut todo, mut seen) = (vec![from], vec![false; p.svcs.len()]);
    while let Some(i) = todo.pop() {
        if i == to {
            return true;
        }
        if std::mem::replace(&mut seen[i], true) {
            continue;
        }
        let s = &p.svcs[i];
        let all = s.needs.iter().flat_map(|w| &w.any).chain(&s.hosts).chain(&s.data);
        todo.extend(all.filter_map(|t| if let To::Svc(t) = t { Some(*t) } else { None }));
    }
    false
}

/// What stops the most, with its numbers.
fn heaviest(p: &Plan, doc: &Document, found: &mut Found) -> usize {
    let mut right: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let one = |b: Broken, own: Option<usize>| {
        let t = truth(p, &b);
        let stops = |e: &End| matches!(e, End::Stops(_) | End::Later);
        // What only carries others, such as Docker, is not counted: they are.
        let carries = |i: usize| p.svcs.iter().any(|s| s.hosts.first() == Some(&To::Svc(i)));
        let services =
            t.svc.iter().enumerate().filter(|(i, e)| Some(*i) != own && !carries(*i) && stops(e)).count();
        (services, t.notice.iter().filter(|e| stops(e)).count())
    };
    for (i, _) in p.devs.iter().enumerate() {
        right.insert(format!("d{i}"), one(Broken { dev: vec![i], ..Broken::default() }, None));
    }
    for (i, _) in p.svcs.iter().enumerate() {
        right.insert(format!("s{i}"), one(Broken { svc: vec![i], ..Broken::default() }, Some(i)));
    }
    let all = tables(doc);
    let empty = Vec::new();
    let rows = all.get("What stops the most").map_or(&empty, |t| &t.rows);
    let mut least = usize::MAX;
    for r in rows {
        let Some(want) = right.get(&r[0]) else { continue };
        // Without anybody in the design there is no number of people, and only then.
        let notice = match r[2].as_str() {
            "Not said" if doc.people.is_empty() => 0,
            n => {
                assert!(!doc.people.is_empty(), "{n} people of none: {r:?}");
                n.parse().unwrap()
            }
        };
        let has: (usize, usize) = (r[1].parse().unwrap(), notice);
        least = least.min(has.0);
        if has != *want {
            let what = if has.0 != want.0 { "services" } else { "people" };
            found.say(format!("what stops the most: {what}"), || {
                format!("{r:?}, right is {want:?}\n{}", tell(p))
            });
        }
    }
    for (name, (services, _)) in &right {
        let listed = rows.iter().any(|r| r[0] == *name);
        if !listed && *services > 1 && (rows.len() < 10 || *services > least) {
            found.say("what stops the most: missing", || {
                format!("{name} takes {services}: {rows:?}\n{}", tell(p))
            });
        }
    }
    rows.len()
}

#[test]
fn the_paper_says_what_the_plan_says() {
    let mut dice = Dice(seed());
    let mut found = Found::default();
    let (mut lines, mut back, mut heavy) = (0, 0, 0);
    let full = Has { through: true, data: true, gaps: true, guesses: true, ..PLAIN };
    for _ in 0..rounds(300) {
        let p = random(&mut dice, full);
        let mut doc = document(&p);
        dress(&mut doc, &mut dice);
        lines += fields(&doc, &mut found);
        let p = random(&mut dice, PLAIN);
        let doc = document(&p);
        back += power(&p, &doc, &mut found);
        heavy += heaviest(&p, &doc, &mut found);
    }
    println!(
        "{lines} services and people, {back} lines after a power cut, {heavy} lines of what stops the most"
    );
    for (what, (n, shown)) in &found.0 {
        println!("== {n} x {what}\n{shown}");
    }
    assert!(found.0.is_empty());
}

/// A need for two of three, and one that is optional, in every text that tells of needs.
#[test]
fn a_need_for_two_is_told_as_one_for_two() {
    let host = |n: usize| Dev {
        rack: None,
        strip: false,
        transfer: false,
        wh: None,
        watts: Some(10.),
        rated: None,
        status: Status::Used,
        kind: if n == 0 { DeviceType::Switch } else { DeviceType::Server },
    };
    let mut p = Plan { devs: (0..5).map(host).collect(), ..Plan::default() };
    p.links = (1..5).map(|n| (0, n, false, How::Link)).collect();
    p.svcs = (1..5).map(|n| Svc { hosts: vec![To::Dev(n)], ..Svc::default() }).collect();
    p.svcs[0].needs = vec![
        Want { any: vec![To::Svc(1), To::Svc(2), To::Svc(3)], least: 2, optional: false },
        Want { any: vec![To::Dev(4)], least: 1, optional: true },
    ];
    let doc = document(&p);
    let both = Broken { svc: vec![1, 2], ..Broken::default() };
    assert_eq!(truth(&p, &both).svc[0], End::Stops(0.));
    let paper = tables(&doc)["What runs here"].rows[0][5].clone();
    let text = |e: nexmap_export::Export| String::from_utf8(e.bytes).unwrap();
    let sheet = text(services::table(&doc));
    let list = nexmap_running::typed::write(&doc);
    println!("documentation: {paper}\nspreadsheet: {}\ntyped list:\n{list}", sheet.lines().nth(1).unwrap());
    let need = |doc: &Document| {
        let s = doc.services.iter().find(|s| s.name == "s0").unwrap();
        s.needs.iter().map(|n| (n.any_of.len(), n.at_least, n.optional)).collect::<Vec<_>>()
    };
    let mut same = doc.clone();
    nexmap_running::typed::enter(&mut same, &list);
    let mut new = Document::new("New");
    nexmap_running::typed::enter(&mut new, &list);
    println!("was {:?}\nin the same design {:?}\nin a new one {:?}", need(&doc), need(&same), need(&new));
    assert_eq!(need(&doc), need(&same));
    assert_eq!(need(&doc), need(&new));
    assert!(!paper.contains("s1 or s2 or s3"));
}
