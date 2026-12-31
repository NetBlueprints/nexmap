//! What is said where the design leaves something open: whether the reason is the true one, whether the
//! Sheet says it wherever it is so and nowhere else, and whether its numbers are those of the Plan.

use nexmap_export::onesheet::Tolls;
use nexmap_export::onesheet::read::Facts;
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
        } else if open.is_empty() && is_said {
            out.push(("the line says that something is open, and nothing is".into(), line));
        } else if !is_said && !cut.is_empty() {
            out.push(("the line is an all-clear, and whether something is cut off is open".into(), line));
        }
    } else if !open.is_empty() && !tolls.all.is_empty() {
        seen.hidden += 1;
    }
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

/// How often there was something to look at.
#[derive(Debug, Default)]
pub struct Seen {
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
fn any(dice: &mut Dice, n: usize) -> (String, Plan, Document) {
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
