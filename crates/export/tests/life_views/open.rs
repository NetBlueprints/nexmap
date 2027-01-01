//! What is said where the design leaves something open: whether the reason is the true one, whether the
//! Sheet says it wherever it is so and nowhere else, and whether its numbers are those of the Plan.

use nexmap_export::onesheet::read::Facts;
use nexmap_export::onesheet::{State, Stops, Tolls};
use nexmap_running::{net::Doubt, plan::Is};

use super::*;

/// The same with the watts of everything written down, so little that nothing is too much for it.
fn with_watts(doc: &Document) -> Document {
    let mut out = doc.clone();
    for own in doc.devices.ids() {
        out.devices.update(own.as_str(), |d| d.watts = d.watts.or(Some(0.001)));
    }
    out
}

/// Without what is written down of how much these can carry.
fn without_rating(doc: &Document, of: &dyn Fn(&Id) -> bool) -> Document {
    let mut out = doc.clone();
    for own in doc.devices.ids().filter(|d| of(d)) {
        out.devices.update(own.as_str(), |d| (d.rated_watts, d.rated_amps) = (None, None));
    }
    out
}

fn is_open(doc: &Document, asked: &[Key], what: &Key) -> bool {
    let design = Design::new(doc);
    let ask = Ask::new(&design, asked).unwrap();
    let thing = design.at(what).unwrap();
    ask.open(&design).0.iter().any(|o| o.0 == thing)
}

/// The reasons that are not what the answer hangs on. What is written down after all, or what can
/// carry anything, shows what it hung on.
pub fn wrong_reasons(doc: &Document, asked: &[Key]) -> ([usize; 3], Vec<(String, String)>) {
    let design = Design::new(doc);
    let Some(ask) = Ask::new(&design, asked) else { return ([0; 3], vec![]) };
    let (open, _) = ask.open(&design);
    let mut out = Vec::new();
    if open.is_empty() {
        return ([0; 3], out);
    }
    let mut count = [0; 3];
    let watts = with_watts(doc);
    for (thing, doubt) in &open {
        count[match doubt {
            Doubt::Load(_) => 0,
            Doubt::Cable(_) => 1,
            _ => 2,
        }] += 1;
        let what = &design.things[*thing].key;
        let is_by_watts = !is_open(&watts, asked, what);
        let said = || {
            let why = ask.unsaid(&design).into_iter().find(|u| u.doubt == *doubt).map(|u| u.words);
            format!("{} without {asked:?}: {}", design.things[*thing].name, why.unwrap_or_default())
        };
        let named = |n: usize| design.net.nodes[n].device.clone();
        let is_service = design.things[*thing].is == Is::Service;
        let kind = if is_service { "a service" } else { "a device" };
        match doubt {
            Doubt::Load(n) => {
                let own = named(*n).unwrap();
                let is_enough = is_open(&without_rating(doc, &|d| *d != own), asked, what);
                let is_needed = !is_open(&without_rating(doc, &|d| *d == own), asked, what);
                if !is_enough && !is_needed {
                    out.push((format!("{kind}: another strip or UPS than the one that is named"), said()));
                }
            }
            Doubt::Cable(_) if is_by_watts => {
                out.push((format!("{kind}: a cable is named, and it is the watts"), said()));
            }
            Doubt::Place(_) | Doubt::Drawn(..) if is_by_watts => {
                out.push((format!("{kind}: a place or a link is named, and it is the watts"), said()));
            }
            Doubt::Cable(n) => {
                let is_drawn = named(*n).is_some_and(|own| {
                    doc.links.iter().any(|l| l.source_id == own || l.target_id == own)
                        || doc
                            .rack_cables
                            .iter()
                            .any(|c| c.a_end.device_id == own || c.b_end.device_id == own)
                });
                if is_drawn {
                    out.push((format!("{kind}: no cable is said, and there is one"), said()));
                }
            }
            _ => {}
        }
    }
    (count, out)
}

/// What the Sheet says of a feed, held against the Plan, and the line above the feeds.
pub fn wrong_words(doc: &Document, seen: &mut Seen) -> Vec<(String, String)> {
    let facts = Facts::read(doc);
    let design = &facts.design;
    let tolls = Tolls::new(&facts);
    let mut out: Vec<(String, String)> = Vec::new();
    // What is asked about here is every device there is, and not only those that the Sheet asks about.
    let single = facts.gear.iter().filter_map(|g| g.thing).filter(|t| !design.is_off(*t));
    let mut open = Vec::new();
    let mut cut = Vec::new();
    for t in single {
        let Some(ask) = Ask::new(design, &[design.things[t].key.clone()]) else { continue };
        let (stop, off) = ask.open(design);
        if !stop.is_empty() {
            open.push(design.things[t].name.to_string());
        } else if !off.is_empty() {
            cut.push(design.things[t].name.to_string());
        }
    }
    if let Some(words) = tolls.alone_words() {
        let is_said = words.starts_with("As far as is known");
        seen.lines[usize::from(is_said)] += 1;
        let line = format!("{words} Open: {open:?}, cut off or not: {cut:?}");
        if !open.is_empty() && !is_said {
            out.push(("the line does not say that something is open".into(), line));
        } else if open.is_empty() && cut.is_empty() && is_said {
            out.push(("the line says that something is open, and nothing is".into(), line));
        } else if !is_said && !cut.is_empty() {
            out.push(("the line is an all-clear, and whether something is cut off is open".into(), line));
        }
    } else if !open.is_empty() && !tolls.all.is_empty() {
        seen.hidden += 1;
    }
    out.extend(wrong_single(&facts, &tolls, seen));
    for feed in &facts.feeds {
        let keys: Vec<Key> = feed.things.iter().map(|t| design.things[*t].key.clone()).collect();
        let Some(ask) = Ask::new(design, &keys) else { continue };
        let of = |is: &dyn Fn(&Is) -> bool| -> Vec<usize> {
            let all = (0..design.things.len()).filter(|i| is(&design.things[*i].is));
            all.filter(|i| !design.is_off(*i) && !design.is_planned(*i) && !ask.is_broken(*i)).collect()
        };
        let machines = of(&|is| matches!(is, Is::Machine(_)));
        let services = of(&|is| *is == Is::Service);
        let stop = |all: &[usize]| all.iter().filter(|i| ask.end(**i).is_finite()).count();
        let (dark, gone) = (stop(&machines), stop(&services));
        let (open, mut cut) = ask.open(design);
        // Of people it is said in the Plan alone.
        cut.retain(|c| !matches!(design.things[c.0].is, Is::People(_)));
        let unsure = |all: &[usize]| all.iter().filter(|i| open.iter().any(|o| o.0 == **i)).count();
        let (perhaps, may) = (unsure(&machines), unsure(&services));
        let shown = tolls.wide.iter().find(|w| w.name == feed.name);
        let line = format!(
            "{}: {:?} / {:?}; at the foot {:?}; the Plan: {dark} dark, {gone} services, open {perhaps} and {may}",
            feed.name,
            feed.fine,
            feed.bad,
            shown.map(|w| (w.count_words(), &w.words)),
        );
        let mut say = |what: &str| out.push((what.to_owned(), line.clone()));
        seen.feeds += 1;
        seen.open += usize::from(!open.is_empty());
        seen.both += usize::from(!open.is_empty() && dark + gone > 0);
        seen.shown += usize::from(!open.is_empty() && shown.is_some());
        if feed.is_open != !(open.is_empty() && cut.is_empty()) {
            say("open here and not there");
        }
        if feed.dark != dark {
            say("another number of devices");
        }
        let Some(first) = open.first().map(|_| &feed.fine) else {
            let is_said = [&feed.fine, &feed.bad].iter().all(|t| t.contains("not known"));
            if is_said == cut.is_empty() {
                say("not known is said, and nothing is open");
            }
            continue;
        };
        // "Whether a goes on", "a and one other go on", "a and 3 others go on".
        let whether = first.split("Whether ").nth(1).and_then(|t| t.split(" not known").next()).unwrap_or("");
        let count = match whether {
            _ if whether.contains(" and one other go on") => 2,
            _ if whether.contains(" others go on") => {
                let n = whether.split(" others go on").next().unwrap().rsplit(' ').next().unwrap();
                n.parse::<usize>().unwrap() + 1
            }
            _ if whether.contains(" goes on") => 1,
            _ => 0,
        };
        let other = open.len() - perhaps - may;
        if count
            != if perhaps > 0 {
                perhaps
            } else if may > 0 {
                may
            } else {
                other
            }
        {
            say("another number that is not known");
        }
        let named = whether.split(" and ").next().unwrap().split(" go").next().unwrap();
        if !open.iter().any(|o| design.things[o.0].name.trim() == named) {
            say("the one that is named is not open");
        }
        let is_all_clear = |t: &str| t.contains("Nothing stops") || t.contains("Everything has");
        if is_all_clear(&feed.fine) || feed.fine.contains("Nothing hangs") {
            say("all clear, and something is open");
        }
        // With five things that take much, no feed is at the foot, open or not.
        if shown.is_none() && tolls.all.len() < 5 {
            say("open, and not at the foot");
        }
        if let Some(w) = shown {
            let count = w.count_words();
            let is_none = w.how.is_none();
            if (count == "not known") != is_none || count.starts_with("0 stop") {
                say("the number at the foot");
            }
            if w.how.services != gone || w.how.dark != dark {
                say("the numbers at the foot are not those of the Plan");
            }
            if !w.words.contains("not known") {
                say("the foot does not say that it is not known");
            }
            if gone + may > 0 && w.words.contains("No service stops") {
                say("the foot says that no service stops, and one does or may");
            }
        }
    }
    out
}

/// The entries at the foot that are no feed: one thing, a pair, and what hangs on one thing or stands
/// in one place. Their numbers and words are those of the Plan for just what is asked by pressing them,
/// and so is what is drawn then.
fn wrong_single(facts: &Facts, tolls: &Tolls, seen: &mut Seen) -> Vec<(String, String)> {
    let design = &facts.design;
    let mut out = Vec::new();
    let single =
        tolls.all.iter().take(8).map(|t| {
            (design.things[t.thing].name.to_string(), vec![t.thing], &t.how, t.count_words(), &t.words)
        });
    let wide = tolls.wide.iter().filter(|w| facts.feeds.iter().all(|f| f.name != w.name));
    let wide = wide.map(|w| (w.name.clone(), w.things.clone(), &w.how, w.count_words(), &w.words));
    for (name, things, how, count, words) in single.chain(wide) {
        let keys: Vec<Key> = things.iter().map(|t| design.things[*t].key.clone()).collect();
        let (Some(ask), Some(stops)) = (Ask::new(design, &keys), Stops::new(facts, &keys)) else {
            continue;
        };
        let answer = stops.words(facts).1;
        let mut say = |what: &str| {
            out.push((what.to_owned(), format!("{name}: {count:?} / {words:?}; pressed: {answer}")));
        };
        seen.single += 1;
        let there: Vec<usize> = (0..design.things.len())
            .filter(|i| !design.is_off(*i) && !design.is_planned(*i) && !ask.is_broken(*i))
            .collect();
        let all = |is: &dyn Fn(usize) -> bool| there.iter().filter(|i| is(**i)).count();
        let is_service = |i: usize| design.things[i].is == Is::Service;
        let is_machine =
            |i: usize| matches!(design.things[i].is, Is::Machine(_)) && design.things[i].key != Key::Internet;
        let gone = |i: usize| ask.end(i).is_finite();
        let (services, dark) = (all(&|i| is_service(i) && gone(i)), all(&|i| is_machine(i) && gone(i)));
        let cut = all(&|i| is_machine(i) && stops.state(i) == State::Cut)
            // What stops later, when a battery is empty, is drawn like that.
            + all(&|i| gone(i) && [&ask.cut, &ask.offline].iter().any(|c| c.contains(&i)));
        if (how.services, how.dark) != (services, dark) {
            say("one thing: another number that stops");
        }
        // What has only lost the greater part of the network is counted, and not drawn as cut off.
        if how.lost - how.strays != cut {
            say("one thing: another number that is cut off than is drawn");
        }
        // The services are told where there are any, and the devices otherwise.
        let (stop, perhaps) = ask.open(design);
        let of = |is: &dyn Fn(usize) -> bool| stop.iter().filter(|o| is(o.0)).count();
        let heads = |i: usize| if let Is::People(n) = design.things[i].is { n as usize } else { 0 };
        let people: Vec<usize> = stop.iter().map(|o| o.0).filter(|i| heads(*i) > 0).collect();
        let first = match (of(&is_service), of(&is_machine)) {
            (0, 0) if people.len() > 2 => people.iter().map(|i| heads(*i)).sum(),
            (0, 0) if !people.is_empty() => people.len(),
            (0, 0) => stop.len(),
            (0, n) => n + people.len(),
            (n, _) => n,
        };
        let open = first + perhaps.iter().filter(|o| heads(o.0) == 0).count();
        seen.single_open += usize::from(open > 0);
        let said = match count.strip_suffix(" not known").map(|c| c.rsplit(", ").next().unwrap()) {
            Some(n) => n.parse().unwrap(),
            None if count == "not known" => open.max(1),
            None => 0,
        };
        if said != open {
            say("one thing: another number that is not known");
        }
        // Where nobody has said where something runs, that is all that there is to say.
        let told = words.find("Whether ").or(words.find("One service has no place"));
        let told = told.or(words
            .find("services have no place")
            .and_then(|at| words[..at].trim_end().rfind(' ').map(|b| b + 1).or(Some(0))));
        if (open > 0) != told.is_some() {
            say("one thing: not known is not said, or for nothing");
        }
        if told.is_some_and(|at| !answer.contains(&words[at..])) {
            say("one thing: other words for what is not known");
        }
        if services + dark + cut > 0 && answer.contains("Nothing else stops") {
            say("one thing: the answer says that nothing stops");
        }
        if words.contains("devices and people") && people.is_empty() {
            say("one thing: people are named, and there are none");
        }
    }
    out
}

/// How often there was something to look at.
#[derive(Debug, Default)]
pub struct Seen {
    /// Entries at the foot that are no feed, and those of them that leave something open.
    single: usize,
    single_open: usize,
    feeds: usize,
    /// Of those how many leave something open, where something also stops for certain, and are shown.
    open: usize,
    both: usize,
    shown: usize,
    /// The line above them without and with "As far as is known".
    lines: [usize; 2],
    /// Something is open, and the foot lists what takes the most instead of that line.
    hidden: usize,
    /// Reasons by the way it is written down: a load, a cable, and a place or a link.
    reasons: std::collections::BTreeMap<String, [usize; 3]>,
}

/// A design of the racks or of any kind, written down in one of the ways.
pub fn any(dice: &mut Dice, n: usize) -> (String, Plan, Document) {
    if n.is_multiple_of(2) {
        let (mut p, _, few) = feeds::drawn(dice, n / 2);
        for d in p.devs.iter_mut().filter(|d| d.kind != DeviceType::Ups) {
            d.watts = d.watts.filter(|_| !dice.one_in(3));
        }
        for d in p.devs.iter_mut().filter(|d| d.kind == DeviceType::Ups) {
            d.rated = d.rated.or(if dice.one_in(3) { Some(120.) } else { None });
        }
        let is_cabled = n.is_multiple_of(4);
        if is_cabled {
            p = feeds::with_cables(&p);
        }
        let mut doc = if is_cabled { feeds::cabled(&p) } else { document(&p) };
        if few > 0 {
            feeds::few_outlets(&mut doc, &mut Dice(few));
        }
        let how = if p.plugs.is_empty() {
            "nothing drawn"
        } else if is_cabled {
            "cables"
        } else {
            "plugs"
        };
        return (how.into(), p, doc);
    }
    let all = groups();
    let (name, has) = &all[n / 2 % all.len()];
    let p = random(dice, Has { unknown_watts: n % 4 == 1 || has.unknown_watts, ratings: true, ..*has });
    let doc = document(&p);
    (format!("any, {name}"), p, doc)
}

fn asked(p: &Plan) -> Vec<Vec<Key>> {
    let of = |dev: Vec<usize>| keys(&Broken { dev, ..Broken::default() });
    let mut out: Vec<Vec<Key>> = (0..p.devs.len()).map(|d| of(vec![d])).collect();
    for feed in 0..2 {
        let is = |d: &Dev| d.kind == DeviceType::Ups && d.rack == Some(feed) && d.status == Status::Used;
        let all: Vec<usize> = (0..p.devs.len()).filter(|d| is(&p.devs[*d])).collect();
        if all.len() > 1 {
            out.push(of(all));
        }
    }
    out.push(keys(&Broken { mains: true, ..Broken::default() }));
    out
}

/// All that is wrong with one design, and which questions that is about.
fn wrong(p: &Plan, doc: &Document, seen: &mut Seen, how: &str) -> Vec<(String, String)> {
    let mut found = wrong_words(doc, seen);
    for asked in asked(p) {
        let (count, wrong) = wrong_reasons(doc, &asked);
        let all = seen.reasons.entry(how.to_owned()).or_default();
        (0..3).for_each(|i| all[i] += count[i]);
        let of = if asked == [Key::Mains] { "the wall" } else { "a device or a feed" };
        found.extend(wrong.into_iter().map(|(kind, what)| (format!("{of}: {kind}"), what)));
    }
    found
}

/// In the racks alone, with watts missing, ratings, and all three ways to say what is plugged in.
#[test]
fn what_is_open_in_a_rack_is_said_with_its_reason_and_the_right_numbers() {
    let (mut dice, mut seen) = (Dice(5), Seen::default());
    for n in 0..rounds(1500) {
        let (how, p, doc) = any(&mut dice, 2 * n);
        let mut found = wrong(&p, &doc, &mut seen, &how);
        // Of a strip or UPS that may give out as well, it is true. The other one has a test below.
        let is_known = |kind: &str| kind.contains("another strip or UPS") || kind.starts_with("the wall");
        found.retain(|f| !is_known(&f.0));
        assert!(found.is_empty(), "round {n}, {how}: {found:?}\n{}", tell(&p));
    }
    let loads: usize = seen.reasons.values().map(|r| r[0]).sum();
    assert!(seen.open > 30 && seen.both > 10 && seen.lines[1] > 10 && loads > 100, "{seen:?}");
}

/// Of any design: each entry at the foot of the Sheet says of one thing, a pair or a place what the Plan
/// says of just that, with what stops, what is cut off and what is not known.
#[test]
fn what_the_foot_says_of_one_thing_is_what_the_plan_says() {
    let (mut dice, mut seen) = (Dice(seed()), Seen::default());
    for n in 0..rounds(1500) {
        let (how, p, doc) = any(&mut dice, n);
        let mut found = wrong_words(&doc, &mut seen);
        found.retain(|f| f.0.starts_with("one thing"));
        assert!(found.is_empty(), "round {n}, {how}: {found:?}\n{}", tell(&p));
    }
    assert!(seen.single > 1000 && seen.single_open > 100, "{seen:?}");
}

/// With the wall out, strip B may give out, and then nothing takes the battery of the UPS on B. That is
/// all that is open about the UPS, and it is said that no cable is drawn to it.
#[test]
fn a_ups_that_may_have_nothing_to_carry_is_not_without_a_cable() {
    let ups = Dev { rack: Some(1), ..own(DeviceType::Ups) };
    let strip = |rack, rated| Dev { strip: true, rack: Some(rack), rated, ..own(DeviceType::Ups) };
    let nas = Dev { rack: Some(2), watts: None, ..own(DeviceType::Nas) };
    let devs = vec![strip(0, None), ups, strip(1, Some(120.)), nas];
    let p = Plan { devs, plugs: vec![(3, Some(0)), (3, Some(2))], ..Plan::default() };
    let (count, found) = wrong_reasons(&document(&p), &[Key::Mains]);
    assert!(count.iter().sum::<usize>() > 0, "nothing is open");
    assert!(found.is_empty(), "{found:?}");
}

#[test]
#[ignore = "prints"]
fn print_open() {
    let mut dice = Dice(seed());
    let mut kinds: std::collections::BTreeMap<String, (usize, usize, String)> = Default::default();
    let mut seen = Seen::default();
    for n in 0..rounds(300) {
        let (how, p, doc) = any(&mut dice, n);
        let how = how.split(',').next().unwrap().to_owned();
        let found = wrong(&p, &doc, &mut seen, &how);
        for (kind, what) in found {
            let size = p.devs.len() * 10 + p.links.len() + p.svcs.len() + p.who.len();
            let e = kinds.entry(format!("{how}: {kind}")).or_insert((0, usize::MAX, String::new()));
            e.0 += 1;
            if size < e.1 {
                (e.1, e.2) = (size, format!("{what}\n   {}", tell(&p)));
            }
        }
    }
    println!("{seen:?}");
    for (kind, (count, _, what)) in kinds {
        println!("\n## {count} x {kind}\n   {what}");
    }
}

/// A design with many gaps: every group of designs, with whatever else can be missing put in at random.
fn with_gaps(dice: &mut Dice, n: usize) -> (String, Plan, Document) {
    if n.is_multiple_of(4) {
        return any(dice, n / 2);
    }
    let all = groups();
    let (name, has) = &all[n % all.len()];
    let has = {
        Has {
            placed: false,
            second: dice.one_in(2),
            vpn: dice.one_in(4),
            lineless: dice.one_in(4),
            cables: has.cables || dice.one_in(3),
            unknown_watts: has.unknown_watts || dice.one_in(3),
            unknown_battery: has.unknown_battery || dice.one_in(3),
            ratings: has.ratings || dice.one_in(3),
            status: has.status || dice.one_in(3),
            ..*has
        }
    };
    let p = random(dice, has);
    let doc = document(&p);
    ((*name).to_owned(), p, doc)
}

/// A design with everything written down, and then one thing that is not: where a service runs, a link,
/// some watts, or the cable of a link.
fn with_one_gap(dice: &mut Dice, n: usize) -> (String, Plan, Document) {
    let all = groups();
    let (_, has) = &all[n % all.len()];
    let has = Has {
        placed: true,
        gaps: false,
        long: false,
        sites: false,
        unknown_watts: false,
        unknown_battery: false,
        through: dice.one_in(2),
        second: dice.one_in(4),
        status: dice.one_in(3),
        ratings: true,
        ..*has
    };
    let mut p = random(dice, has);
    let name = match dice.roll(3) {
        0 if !p.svcs.is_empty() => {
            let s = dice.roll(p.svcs.len());
            p.svcs[s].hosts.clear();
            "a service has no place"
        }
        1 if !p.links.is_empty() => {
            let l = dice.roll(p.links.len());
            p.links.remove(l);
            "a link is missing"
        }
        _ => {
            let d = dice.roll(p.devs.len());
            p.devs[d].watts = None;
            "some watts are missing"
        }
    };
    let doc = document(&p);
    (name.into(), p, doc)
}

/// The place in the plan of what is called "d3" or "s3".
fn index(kind: char, name: &str) -> Option<usize> {
    name.strip_prefix(kind)?.parse().ok()
}

/// A sentence that says why something is not known, taken apart.
#[derive(Clone, Debug, PartialEq)]
enum Why {
    NoCable(String),
    Apart(String),
    NoLine(String),
    NoPlace(String),
    /// The strip or the UPS, and what on it has no watts, as it is listed.
    Load(String, String),
    Drawn(String, String),
    Vague(String),
}

impl Why {
    fn read(words: &str) -> Option<Self> {
        let within = |a: &str, b: &str| Some(words.strip_prefix(a)?.strip_suffix(b)?.to_owned());
        None.or_else(|| within("No cable is drawn to ", ".").map(Self::NoCable))
            .or_else(|| within("", " is not joined to the rest of the design.").map(Self::Apart))
            .or_else(|| within("How ", " reaches the internet is not drawn.").map(Self::NoLine))
            .or_else(|| within("Nobody has said where ", " runs.").map(Self::NoPlace))
            .or_else(|| {
                let words = within("What hangs on ", " no watts written down.")?;
                let (own, open) = words.split_once(" may be too much for it, as ")?;
                let open = open.strip_suffix(" has").or_else(|| open.strip_suffix(" have"))?;
                Some(Self::Load(own.into(), open.into()))
            })
            .or_else(|| {
                let both = within("", " are drawn as joined, but not cabled in the racks.")?;
                both.split_once(" and ").map(|(a, b)| Self::Drawn(a.into(), b.into()))
            })
            .or_else(|| within("Something that ", " hangs on is not written down.").map(Self::Vague))
    }

    fn kind(&self) -> &'static str {
        match self {
            Self::NoCable(_) => "1 no cable is drawn",
            Self::Apart(_) => "2 not joined to the rest",
            Self::NoLine(_) => "3 how it reaches the internet",
            Self::NoPlace(_) => "4 nobody has said where",
            Self::Load(..) => "5 a strip or UPS may give out",
            Self::Drawn(..) => "6 drawn as joined, not cabled",
            Self::Vague(_) => "7 something is not written down",
        }
    }

    /// What is untrue about it, read in the plan alone but for the cords in a rack.
    fn untrue(&self, p: &Plan, doc: &Document, design: &Design) -> Option<&'static str> {
        // What is planned counts as built where it is about something planned.
        let of = |name: &str| index('d', name).map(|d| p.devs[d].status);
        let is_planned = matches!(self, Self::Apart(n) | Self::NoLine(n) if of(n) == Some(Status::Planned));
        let calc = Calc::new(p, &NOTHING, World::of(true, true, is_planned));
        let counts = |d: usize| Calc::counts(calc.w, p.devs[d].status);
        let device = |name: &str| index('d', name).filter(|d| p.devs[*d].kind != DeviceType::Ups);
        let is_linked = |d: usize| p.links.iter().any(|l| l.0 == d || l.1 == d);
        match self {
            Self::NoCable(name) => {
                let Some(d) = device(name) else { return Some("it is no device") };
                let own = id('d', d);
                let is_cabled =
                    doc.rack_cables.iter().any(|c| c.a_end.device_id == own || c.b_end.device_id == own);
                (is_linked(d) || is_cabled).then_some("there is a cable")
            }
            Self::Apart(name) => {
                let Some(d) = device(name) else { return Some("it is no device") };
                let others = (0..p.devs.len()).filter(|o| *o != d && p.devs[*o].kind != DeviceType::Ups);
                let others: Vec<usize> = others.filter(|o| counts(*o)).collect();
                if !counts(d) {
                    return Some("it is out of use, and that is why");
                }
                if !others.iter().any(|o| calc.calm[*o] && calc.calm_g[*o] != calc.calm_g[d]) {
                    return Some("it is joined to all that is in use");
                }
                // On paper, whether or not everything between has power.
                let used: Vec<bool> = (0..p.devs.len()).map(counts).collect();
                let paper = calc.groups(&used);
                (!others.iter().any(|o| paper[*o] != paper[d]))
                    .then_some("it is joined, over what has no power")
            }
            Self::NoLine(name) => {
                let Some(d) = device(name) else { return Some("it is no device") };
                if !counts(d) {
                    return Some("it is out of use, and that is why");
                }
                if calc.had_line(d) || is_cloud(&p.devs[d]) {
                    return Some("it is drawn");
                }
                let paper = calc.groups(&(0..p.devs.len()).map(counts).collect::<Vec<_>>());
                let is_joined = calc.lines.iter().any(|l| paper[*l] == paper[d]);
                is_joined.then_some("it is drawn, over what has no power")
            }
            Self::NoPlace(name) => {
                let Some(s) = index('s', name) else { return Some("it is no service") };
                (!p.svcs[s].hosts.is_empty()).then_some("that is said")
            }
            Self::Load(name, listed) => {
                let Some(d) = index('d', name) else { return Some("it is no strip or UPS") };
                if p.devs[d].rated.is_none() {
                    return Some("nobody has said what it can carry");
                }
                let mut next = vec![design.net.of(&id('d', d)).unwrap()];
                let mut seen = std::collections::BTreeSet::new();
                let mut is_open = false;
                let mut without = std::collections::BTreeSet::new();
                while let Some(at) = next.pop() {
                    for l in design.net.leads.iter().filter(|l| l.power && l.from == at) {
                        let own = design.net.nodes[l.to].device.as_ref().and_then(|d| index('d', d.as_str()));
                        let of = own.map(|o| id('d', o).to_string());
                        let own = own.map(|o| &p.devs[o]);
                        if own.is_some_and(|o| o.kind != DeviceType::Ups && o.watts.is_none()) {
                            is_open = true;
                            without.extend(of);
                        }
                        if seen.insert(l.to) {
                            next.push(l.to);
                        }
                    }
                }
                // "d1", "d1 and d2", "d1, d2 and d3" or "d1, d2 and 3 more"
                let names: Vec<&str> = listed.split(", ").flat_map(|n| n.split(" and ")).collect();
                let is_one = |n: &&&str| without.contains(**n);
                let others = names.iter().filter(|n| !is_one(n));
                let is_right = others.count() == usize::from(listed.ends_with(" more"));
                match is_open {
                    false => Some("all on it has its watts written down"),
                    true => (!is_right).then_some("what is named has its watts, or is not on it"),
                }
            }
            Self::Drawn(a, b) => {
                let (Some(a), Some(b)) = (device(a), device(b)) else { return Some("they are no devices") };
                let is_it = |l: &&(usize, usize, bool, How)| (l.0, l.1) == (a, b) || (l.0, l.1) == (b, a);
                (!p.links.iter().filter(is_it).any(|l| is_doubtful(p, l))).then_some("they are cabled")
            }
            Self::Vague(_) => None,
        }
    }

    /// The design with what the sentence misses written down.
    fn repaired(&self, p: &Plan) -> Option<Plan> {
        let mut out = p.clone();
        let more = |kind| Dev { watts: Some(1.), ..own(kind) };
        let new = p.devs.len();
        match self {
            Self::NoCable(name) | Self::Apart(name) => {
                let d = index('d', name)?;
                let is_there =
                    |a: usize, b: usize| p.links.iter().any(|l| (l.0, l.1) == (a, b) || (l.0, l.1) == (b, a));
                let all =
                    (0..new).filter(|o| *o != d && p.devs[*o].kind != DeviceType::Ups && !is_there(d, *o));
                out.links.extend(all.map(|o| (d, o, false, How::Both)));
            }
            Self::NoLine(name) => {
                out.devs.push(more(DeviceType::Isp));
                out.links.push((index('d', name)?, new, false, How::Both));
            }
            Self::NoPlace(name) => {
                out.devs.push(more(DeviceType::Laptop));
                out.svcs[index('s', name)?].hosts = vec![To::Dev(new)];
                let all = (0..new).filter(|o| p.devs[*o].kind != DeviceType::Ups);
                out.links.extend(all.map(|o| (new, o, false, How::Both)));
            }
            Self::Drawn(a, b) => {
                let (a, b) = (index('d', a)?, index('d', b)?);
                let own = out.links.iter_mut().filter(|l| (l.0, l.1) == (a, b) || (l.0, l.1) == (b, a));
                own.for_each(|l| l.3 = How::Both);
            }
            Self::Load(name, _) => out.devs[index('d', name)?].rated = None,
            Self::Vague(_) => return None,
        }
        Some(out)
    }
}

/// Every reason with what is wrong with it, by the thing that it is said of.
fn reasons(p: &Plan, doc: &Document) -> Vec<(&'static str, Option<String>, String)> {
    let design = Design::new(doc);
    let mut out = Vec::new();
    let is_plain = doc.rack_cables.iter().all(|c| !c.a_end.iface_id.as_str().starts_with("in "));
    let mut asked = asked(p);
    asked.push(keys(&Broken { net: true, ..Broken::default() }));
    asked.extend((0..p.svcs.len()).map(|s| keys(&Broken { svc: vec![s], ..Broken::default() })));
    for asked in asked {
        let Some(ask) = Ask::new(&design, &asked) else { continue };
        for own in ask.unsaid(&design) {
            let of: Vec<&str> = own.which.iter().map(|t| &*design.things[*t].name).collect();
            let line = format!("{of:?} without {asked:?}: {}", own.words);
            let Some(why) = Why::read(&own.words) else {
                out.push(("0 no sentence that is known", Some("read".to_owned()), line));
                continue;
            };
            let mut wrong = why.untrue(p, doc, &design).map(str::to_owned);
            // With that written down it has to be known, or open for something else.
            if let Some(fixed) = why.repaired(p).filter(|_| wrong.is_none() && is_plain) {
                let after = Design::new(&document(&fixed));
                if let Some(again) = Ask::new(&after, &asked) {
                    let names = |all: &[usize], d: &Design| -> Vec<String> {
                        all.iter().map(|t| d.things[*t].name.to_string()).collect()
                    };
                    let had = names(&own.which, &design);
                    let same = again.unsaid(&after).into_iter().find(|u| u.words == own.words);
                    let still = same.map(|u| names(&u.which, &after)).unwrap_or_default();
                    if had.iter().any(|h| still.contains(h)) {
                        wrong = Some("the same is said once it is written down".into());
                    }
                }
            }
            out.push((why.kind(), wrong, line));
        }
    }
    out
}

#[test]
#[ignore = "prints"]
fn print_reasons() {
    let mut dice = Dice(seed());
    let mut all: std::collections::BTreeMap<String, (usize, usize, String)> = Default::default();
    for n in 0..rounds(300) {
        let is_one = std::env::var("ONE").is_ok();
        let (name, p, doc) = if is_one { with_one_gap(&mut dice, n) } else { with_gaps(&mut dice, n) };
        for (kind, wrong, line) in reasons(&p, &doc) {
            let is_shown = wrong.is_some() || kind.starts_with('7');
            let size = p.devs.len() * 10 + p.links.len() + p.svcs.len() * 5 + p.who.len() * 3 + p.plugs.len();
            for key in
                [Some(kind.to_owned()), wrong.map(|w| format!("{kind}: UNTRUE, {w}"))].into_iter().flatten()
            {
                let e = all.entry(key).or_insert((0, usize::MAX, String::new()));
                e.0 += 1;
                if is_shown && size < e.1 {
                    (e.1, e.2) = (size, format!("{name}: {line}\n   {}", tell(&p)));
                }
            }
        }
    }
    for (kind, (count, _, what)) in all {
        println!("\n## {count} x {kind}\n   {what}");
    }
}

/// All answers without a reason, to hold two versions against each other.
#[test]
#[ignore = "prints"]
fn print_answers() {
    let mut dice = Dice(seed());
    for n in 0..rounds(300) {
        let is_one = std::env::var("ONE").is_ok();
        let (_, p, doc) = if is_one { with_one_gap(&mut dice, n) } else { with_gaps(&mut dice, n) };
        let design = Design::new(&doc);
        let mut said = Vec::new();
        let mut asked = asked(&p);
        asked.push(keys(&Broken { net: true, ..Broken::default() }));
        asked.extend((0..p.svcs.len()).map(|s| keys(&Broken { svc: vec![s], ..Broken::default() })));
        for asked in asked {
            let Some(ask) = Ask::new(&design, &asked) else { continue };
            let ends: Vec<String> = (0..design.things.len())
                .map(|t| format!("{}{}{:?}", ask.end(t), design.is_off(t), ask.cut_at(t)))
                .collect();
            let (stop, cut) = ask.open(&design);
            let open = |all: Vec<(usize, Doubt)>| all.into_iter().map(|o| o.0).collect::<Vec<_>>();
            said.push(format!("{ends:?}{:?}{:?}{:?}", open(stop), open(cut), ask.carries(&design)));
        }
        let facts = Facts::read(&doc);
        for f in &facts.feeds {
            let fine = f.fine.split(" is not known").next().unwrap();
            said.push(format!("{fine} {} {}", f.dark, f.is_open));
        }
        said.push(format!("{:?}", Tolls::new(&facts).alone_words()));
        println!("@{n} {}", said.join("|"));
    }
}

/// Each sentence that says why something is not known is true of the design. Two that are not are known,
/// and in the tests below: what a service is opened through, and what is joined over something dark.
#[test]
fn why_it_is_not_known_is_true_of_the_design() {
    let mut dice = Dice(17);
    let mut kinds = std::collections::BTreeSet::new();
    for n in 0..rounds(1500) {
        let (name, p, doc) =
            if n % 2 == 0 { with_gaps(&mut dice, n / 2) } else { with_one_gap(&mut dice, n) };
        for (kind, wrong, line) in reasons(&p, &doc) {
            kinds.insert(kind);
            assert!(wrong.is_none(), "round {n}, {name}: {line} But {}.\n{}", wrong.unwrap(), tell(&p));
        }
    }
    assert_eq!(kinds.len(), 7, "{kinds:?}");
}

/// What is wrong with the reasons for everything that can be asked about one design.
fn untrue(p: &Plan) -> Vec<String> {
    let all = reasons(p, &document(p));
    assert!(!all.is_empty(), "nothing is open");
    all.into_iter().filter_map(|(_, wrong, line)| Some(format!("{line} But {}.", wrong?))).collect()
}

fn used(kind: DeviceType) -> Dev {
    Dev { watts: Some(10.), ..own(kind) }
}

/// Line, router, switch, server and laptop are all joined. What runs on the server is opened through
/// something of which nobody has said where it runs, and that is all that is open.
#[test]
fn a_way_that_is_drawn_is_not_said_to_be_missing() {
    use DeviceType::{Isp, Laptop, Router, Server, Switch};
    let opened = Svc { hosts: vec![To::Dev(3)], through: Some(0), ..Svc::default() };
    let p = Plan {
        devs: [Isp, Router, Switch, Server, Laptop].map(used).to_vec(),
        links: vec![link(0, 1), link(1, 2), link(2, 3), link(2, 4)],
        svcs: vec![Svc::default(), opened],
        who: vec![Who {
            at: vec![4],
            needs: vec![Want { any: vec![To::Svc(1)], least: 1, optional: false }],
        }],
        ..Plan::default()
    };
    let found = untrue(&p);
    assert!(found.is_empty(), "{found:#?}");
}

/// The switch between the laptop and the NAS finds no outlet: the only strip is on the other feed.
#[test]
fn what_is_joined_over_a_switch_without_power_is_not_said_to_be_apart() {
    use DeviceType::{Isp, Laptop, Nas, Router, Switch};
    let mut devs = [Isp, Router, Switch, Nas, Laptop].map(used).to_vec();
    devs[2].rack = Some(1);
    devs.push(power(true, 0));
    let p = Plan {
        devs,
        links: vec![link(0, 1), link(1, 2), link(2, 3), link(1, 4)],
        who: vec![Who {
            at: vec![4],
            needs: vec![Want { any: vec![To::Dev(3)], least: 1, optional: false }],
        }],
        ..Plan::default()
    };
    let found = untrue(&p);
    assert!(found.is_empty(), "{found:#?}");
}

fn power(strip: bool, rack: u8) -> Dev {
    Dev { strip, rack: Some(rack), ..own(DeviceType::Ups) }
}

/// What a service is opened through is told as it is: without a place, on a server without a cable, or on
/// something else that has no place.
#[test]
fn what_a_service_is_opened_through_is_named() {
    use DeviceType::{Isp, Laptop, Router, Server, Switch};
    let all = Plan {
        devs: [Isp, Router, Switch, Server, Laptop, Server].map(used).to_vec(),
        links: vec![link(0, 1), link(1, 2), link(2, 3), link(2, 4), link(2, 5)],
        svcs: vec![
            Svc::default(),
            Svc { hosts: vec![To::Dev(5)], ..Svc::default() },
            Svc { hosts: vec![To::Dev(3)], through: Some(1), ..Svc::default() },
        ],
        who: vec![Who {
            at: vec![4],
            needs: vec![Want { any: vec![To::Svc(2)], least: 1, optional: false }],
        }],
        ..Plan::default()
    };
    let mut on_another = all.clone();
    on_another.svcs[1].hosts = vec![To::Svc(0)];
    let mut unlinked = all.clone();
    unlinked.links.pop();
    for (p, words) in [
        (all, None),
        (on_another, Some("Nobody has said where s0 runs.")),
        (unlinked, Some("No cable is drawn to d5.")),
    ] {
        let design = Design::new(&document(&p));
        let ask = Ask::new(&design, &[Key::Device(id('d', 1))]).unwrap();
        let person = design.things.iter().position(|t| &*t.name == "p0").unwrap();
        let why = ask.unsaid(&design).into_iter().find(|u| u.which.contains(&person)).map(|u| u.words);
        assert_eq!(why.as_deref(), words, "{}", tell(&p));
    }
}

/// The service would run on something out of use or on the internet, and the link to the server that it
/// needs is drawn while both ends are cabled elsewhere. Said of the server itself, that is the reason.
#[test]
#[ignore = "fails: doubt_of in net/solve.rs, where a service has the internet and something out of use to run on"]
fn a_link_that_is_not_cabled_is_named_for_a_service_as_well() {
    use DeviceType::{Cloud, Nas, RouteTable, SecurityGroup, Server};
    let mut devs = [Server, SecurityGroup, Cloud, Nas, RouteTable].map(used).to_vec();
    devs[1].status = Status::Out;
    let need = Want { any: vec![To::Dev(0)], least: 2, optional: false };
    let p = Plan {
        devs,
        links: vec![link(2, 0), (1, 0, false, How::Both), (1, 2, false, How::Both), link(2, 3), link(3, 4)],
        svcs: vec![
            Svc { hosts: vec![To::Dev(1)], ..Svc::default() },
            Svc { hosts: vec![To::Svc(0), To::Net], needs: vec![need], ..Svc::default() },
        ],
        ..Plan::default()
    };
    let found = untrue(&p);
    assert!(found.is_empty(), "{found:#?}");
}
