//! What the app says about power, in every place that says something about it: the racks, their
//! score, their suggestions, the test of a feed, What helps most, Rooms and Lifelines, and the
//! sheet to print. The projects in `power/` are those in which two of them once disagreed.

#![allow(clippy::unwrap_used)]

use std::collections::{BTreeSet, HashSet};

use nexmap_advice::{Scope, look};
use nexmap_export::onesheet::{Facts, Tolls};
use nexmap_model::{Document, Id};
use nexmap_rack::{
    Feed, Fleet, Focus, analyse,
    gear::{feed_of_source, is_pdu, is_rack_ups, is_transfer_switch},
    parts::supplies_of,
    power::{DarkReason, leads},
    without_power,
};
use nexmap_running::{
    examples::Example,
    net::{Net, Upset},
    plan::{Ask, Design, Is, Key, Weights},
    tale::{Tale, words},
};

const PROJECTS: [(&str, &str); 15] = [
    ("atsroom", include_str!("power/atsroom.nexmap")),
    ("atsroom3", include_str!("power/atsroom3.nexmap")),
    ("atst", include_str!("power/atst.nexmap")),
    ("atsups", include_str!("power/atsups.nexmap")),
    ("atsupsb", include_str!("power/atsupsb.nexmap")),
    ("b1", include_str!("power/b1.nexmap")),
    ("both", include_str!("power/both.nexmap")),
    ("dark2", include_str!("power/dark2.nexmap")),
    ("darkf", include_str!("power/darkf.nexmap")),
    ("equal", include_str!("power/equal.nexmap")),
    ("hallnone", include_str!("power/hallnone.nexmap")),
    ("homesw", include_str!("power/homesw.nexmap")),
    ("ladder", include_str!("power/ladder.nexmap")),
    ("new1", include_str!("power/new1.nexmap")),
    ("v3", include_str!("power/v3.nexmap")),
];

/// Takes out some gear with its cords.
fn without(document: &Document, gone: impl Fn(&nexmap_model::Device) -> bool) -> Document {
    let mut out = document.clone();
    let ids: Vec<Id> = document.devices.iter().filter(|d| gone(d)).map(|d| d.id.clone()).collect();
    for id in &ids {
        out.devices.remove(id.as_str());
    }
    let cut: Vec<Id> = document
        .rack_cables
        .iter()
        .filter(|c| ids.contains(&c.a_end.device_id) || ids.contains(&c.b_end.device_id))
        .map(|c| c.id.clone())
        .collect();
    for id in cut {
        out.rack_cables.remove(id.as_str());
    }
    out
}

/// Everything that comes with NexMap to begin from.
fn shipped() -> Vec<(String, Document)> {
    let mut all = Vec::new();
    for room in nexmap_rack::rooms::ready() {
        let key = room.key();
        all.push((format!("the room {key}"), room.document(Default::default())));
        all.extend(room.on_both_sides(Default::default()).map(|d| (format!("both sides of {key}"), d)));
    }
    for template in nexmap_plan::templates::TEMPLATES {
        all.push((template.key.into(), nexmap_plan::templates::build(template.key).unwrap()));
    }
    all.extend(Example::ALL.iter().map(|e| (e.name().into(), e.document())));
    all
}

/// Nothing that comes with NexMap contradicts itself, nor has gear that no outlet is left for.
#[test]
fn what_comes_with_it_has_power_everywhere() {
    let all = shipped();
    assert!(all.len() > 20, "{}", all.len());
    for (name, document) in all {
        assert_eq!(without_power(&document), Vec::<Id>::new(), "{name}");
        let racks = analyse(&document, Focus::default()).racks;
        assert!(racks.iter().all(|r| !r.power.is_open()), "{name}: a rack in which nobody can say");
        in_every_state(&document, &name);
    }
}

#[test]
fn every_place_gives_one_answer_about_power() {
    for (name, text) in PROJECTS {
        in_every_state(&nexmap_model::load(text.as_bytes()).unwrap().document, name);
    }
    // Projects of one's own, to look at them the same way.
    let Ok(folder) = std::env::var("NEXMAP_PROJECTS") else { return };
    for file in std::fs::read_dir(folder).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_some_and(|e| e == "nexmap")
            && let Ok(loaded) = nexmap_model::load(&std::fs::read(&path).unwrap())
        {
            in_every_state(&loaded.document, &path.display().to_string());
        }
    }
}

/// As it is, and with one thing or another taken out.
fn in_every_state(document: &Document, name: &str) {
    {
        let is_strip = |d: &nexmap_model::Device| is_pdu(d) && !is_transfer_switch(d);
        agree(document, name);
        agree(&without(document, is_strip), &format!("{name} without a strip"));
        agree(&without(document, |d| is_pdu(d) || is_rack_ups(d)), &format!("{name} without a source"));
        for feed in Feed::BOTH {
            let own = |d: &nexmap_model::Device| is_strip(d) && feed_of_source(d) == feed;
            agree(&without(document, own), &format!("{name} without the strips on {feed}"));
        }
        let mut bare = document.clone();
        bare.rack_cables = Default::default();
        agree(&bare, &format!("{name} without a cable"));
        // Each cord pulled, where there are few.
        if document.devices.len() < 20 {
            for cable in document.rack_cables.iter() {
                let mut pulled = document.clone();
                pulled.rack_cables.remove(cable.id.as_str());
                agree(&pulled, &format!("{name} without {}", cable.id));
            }
        }
    }
}

fn agree(document: &Document, what: &str) {
    let all = analyse(document, Focus::default());
    let fleet = Fleet::new(document);
    let helps = look(document, Scope::Racks, &|| false, &mut |_| {}).unwrap();
    let helps_all = look(document, Scope::Everything, &|| false, &mut |_| {}).unwrap();
    let notes = helps.notes.join(" ");
    let net = Net::new(document);
    let suggested = |id: String| all.suggestions.iter().any(|s| s.id == id);
    let powered: usize = all.racks.iter().map(|r| r.power.powered()).sum();

    // Which gear is dark.
    let dark: BTreeSet<Id> = all.racks.iter().flat_map(|r| r.power.dark_now()).collect();
    assert_eq!(dark, without_power(document).into_iter().collect(), "{what}");
    let in_rooms = net.dark.iter().filter_map(|n| net.nodes[*n].device.clone());
    assert_eq!(dark, in_rooms.collect(), "{what}: Rooms");
    let calm = Tale::calm(&net);
    let off = |n: &usize| calm.level(*n, 0.) == 0.;
    let drawn_off = (0..net.nodes.len()).filter(off).filter_map(|n| net.nodes[n].device.clone());
    assert_eq!(dark, drawn_off.collect(), "{what}: drawn as off in Rooms");
    let rest = words(&net, &calm, 0.);
    assert_eq!(rest.what.contains("no power yet"), !dark.is_empty(), "{what}: {rest:?}");
    let told: BTreeSet<Id> = helps.lines.iter().flat_map(|l| l.wakes.clone()).collect();
    assert!(told.is_subset(&dark), "{what}: What helps most wakes what is on");
    assert!(dark == told || notes.contains("no power even now"), "{what}: {notes}");
    assert!(!dark.is_empty() || !notes.contains("no power even now"), "{what}: {notes}");
    for report in &all.racks {
        let own = report.power.dark_now().len();
        let said = report.health.dark.clone();
        assert_eq!(said.is_some(), own > 0, "{what}: {said:?}");
        assert!(said.is_none_or(|s| s.starts_with(&format!("{own} device"))), "{what}");
    }

    // Whether there is a strip, or nobody can know.
    let open: Vec<_> = all.racks.iter().filter(|r| r.power.is_open()).collect();
    for report in &all.racks {
        let is_open = report.power.is_open();
        assert_eq!(report.health.score.is_none(), is_open, "{what}: the score");
        // Not of gear with a single cord either, unless that is drawn into something.
        for failure in all.failures.iter().filter(|_| is_open) {
            for id in fleet.gear_in(report.rack.as_str()).iter().map(|d| &d.id) {
                let known = report.power.cords_of(id).all(|c| c.plug.is_some());
                let held =
                    matches!(failure.dark.get(id), Some(DarkReason::UpsOverload | DarkReason::Unpowered));
                assert!(known || held || !failure.dark.contains_key(id), "{what}: {id}");
            }
        }
        assert_eq!(suggested(format!("pdu-none-{}", report.rack)), is_open, "{what}: suggestions");
    }
    if !open.is_empty() {
        for said in [&notes, &helps_all.notes.join(" ")] {
            assert!(!said.contains("Nothing goes dark here"), "{what}: {said}");
            assert!(!said.contains("nothing to add") && !said.contains("Whatever else"), "{what}: {said}");
        }
        assert!(
            !helps.lines.is_empty()
                || notes.contains("no power strip")
                || notes.contains("power strip on each"),
            "{what}: {notes}"
        );
    }

    // What goes dark if a feed fails.
    for (feed, failure) in Feed::BOTH.into_iter().zip(&all.failures) {
        let mut goes: BTreeSet<Id> = BTreeSet::new();
        let mut held: BTreeSet<Id> = BTreeSet::new();
        for report in &all.racks {
            let own = report.power.dark_if(feed);
            for device in fleet.gear_in(report.rack.as_str()) {
                let id = &device.id;
                if report.power.cords_of(id).next().is_none() {
                    continue;
                }
                let is_dark = own.contains(id);
                let off = dark.contains(id);
                assert_eq!(failure.dark.contains_key(id), is_dark || off, "{what}: {}", device.name);
                let fate = report.power.fate(id, failure).unwrap();
                assert_eq!(fate.loses_power, is_dark || off, "{what}: {} {}", device.name, fate.text);
                let unknown = failure.unknown.contains(id);
                assert_eq!(unknown, report.power.is_open() && !is_dark && !off, "{what}: {}", device.name);
                assert_eq!(fate.text.contains("not known"), unknown, "{what}: {}", fate.text);
                assert_eq!(failure.up.contains(id), !is_dark && !off && !unknown, "{what}");
            }
            let too_much =
                |id: &Id| matches!(failure.dark[id], DarkReason::UpsOverload | DarkReason::StripTrips);
            held.extend(own.iter().filter(|id| too_much(id)).cloned());
            // A whole score is only for a rack where nothing goes dark.
            let off = report.power.dark_now();
            assert!(report.health.score != Some(100) || own.is_empty() && off.is_empty(), "{what}");
            goes.extend(own);
        }
        let words = failure.summary();
        assert_eq!(words.contains("not known"), !failure.unknown.is_empty(), "{what}: {words}");
        assert!(!words.contains("nothing loses power") || failure.unknown.is_empty(), "{what}: {words}");
        assert!(!words.contains("nothing loses power") || goes.is_empty(), "{what}: {words}");
        let says_well = notes.contains("Nothing goes dark");
        assert!(!says_well || goes.is_empty(), "{what}: {notes}");

        // Rooms and Lifelines go by the cords alone, and by those they agree.
        let cords = leads(document);
        let sources = document.devices.iter().filter(|d| {
            d.rack_id.is_some()
                && !is_transfer_switch(d)
                && (is_pdu(d) || is_rack_ups(d))
                && cords.feeds_on(&d.id) == Feed::BOTH.map(|f| f == feed)
        });
        let broken: Vec<usize> = sources.filter_map(|d| net.of(&d.id)).collect();
        if broken.is_empty() {
            continue;
        }
        let state = net.solve(&Upset { broken: broken.into_iter().collect(), ..Default::default() });
        for report in all.racks.iter().filter(|r| !r.power.is_open()) {
            for device in fleet.gear_in(report.rack.as_str()) {
                let id = &device.id;
                if report.power.cords_of(id).next().is_none() || dark.contains(id) || held.contains(id) {
                    continue;
                }
                let Some(node) = net.of(id) else { continue };
                assert_eq!(!state.up[node], goes.contains(id), "{what}, feed {feed}: {}", device.name);
            }
        }
    }

    // What is fed by which input, and which cords are drawn.
    for report in &all.racks {
        let mut drawn = (0, 0);
        for device in fleet.gear_in(report.rack.as_str()) {
            let supplies = supplies_of(device);
            for supply in &supplies {
                if let Some(cord) = report.power.cord_in(&device.id, &supply.part.id) {
                    drawn.0 += usize::from(cord.drawn);
                    drawn.1 += usize::from(cord.drawn || cord.plug.is_some());
                }
            }
            if !is_transfer_switch(device) {
                continue;
            }
            let on = report.power.inputs[&device.id].1;
            let both = on == [true; 2];
            let one = on[0] != on[1];
            assert_eq!(suggested(format!("input-{}", device.id)), one, "{what}: {}", device.name);
            for supply in &supplies {
                let stays = report.power.survives_without(&device.id, &supply.part.id);
                let own = report.power.cord_in(&device.id, &supply.part.id).unwrap();
                assert!(!both || stays, "{what}: with both inputs in, either is enough");
                assert!(!one || own.plug.is_none() || !stays, "{what}: the only input that gives power");
            }
        }
        assert_eq!(report.power.drawn, drawn, "{what}: the cords that are drawn");
    }

    // The sheet to print says that all is well only where it is.
    let facts = Facts::read(document);
    let tolls = Tolls::new(&facts);
    for feed in Feed::BOTH {
        let goes: usize = all.racks.iter().map(|r| r.power.dark_if(feed).len()).sum();
        let Some(said) = facts.feeds.iter().find(|f| f.name == format!("Feed {feed}")) else {
            assert_eq!(goes, 0, "{what}: nothing on the sheet about feed {feed}");
            continue;
        };
        let well = said.fine.contains("Everything has the other feed");
        let both = facts.feeds.len() == 2;
        assert_eq!(well, both && goes == 0 && open.is_empty() && dark.is_empty(), "{what}: {}", said.fine);
        // Either it is said of the feed, or of the one thing that it is.
        let told = tolls.all.iter().any(|t| said.things.contains(&t.thing) && t.dark >= goes);
        let told = told || tolls.wide.iter().any(|w| w.name == said.name && w.dark == goes);
        assert!(told || goes == 0 || tolls.all.len() > 4, "{what}: {goes} go dark with feed {feed}");
    }
    assert!(tolls.wide.iter().all(|w| !w.words.is_empty()));
    assert_eq!(tolls.off.is_some(), !dark.is_empty(), "{what}: {:?}", tolls.off);
    let on_battery = facts.batteries.iter().flat_map(|b| &b.feeds).map(|(g, _)| &facts.gear[*g].id);
    assert!(on_battery.into_iter().all(|id| !dark.contains(id)), "{what}: dark gear is on a UPS");

    // Lifelines never says that something runs, stops or is missed which is off all the time.
    let design = Design::new(document);
    let is_off = |i: &usize| design.is_off(*i);
    let off: HashSet<usize> = (0..design.things.len()).filter(is_off).collect();
    let own = off.iter().filter(|i| matches!(design.things[**i].is, Is::Machine(_)));
    let own: BTreeSet<Id> = own.filter_map(|i| design.things[*i].key.device().cloned()).collect();
    assert!(own.is_subset(&dark) && !dark.is_empty() || own.is_empty(), "{what}: Lifelines");
    assert!(off.iter().all(|i| design.off_words(*i).is_some()), "{what}");
    let services = design.things.iter().filter(|t| t.is == Is::Service).count();
    let quiet = off.iter().filter(|i| design.things[**i].is == Is::Service).count();
    for thing in design.things.iter().filter(|t| !matches!(t.is, Is::Service | Is::People(_))) {
        let Some(ask) = Ask::whole(&design, std::slice::from_ref(&thing.key)) else { continue };
        let (now, later, on) = ask.count(&design);
        assert_eq!(now + later + on + quiet, services, "{what}: without {}", thing.name);
        let named = ask.back(&design).into_iter().chain(ask.cut.clone()).chain(ask.cut_people.clone());
        assert!(named.into_iter().all(|i| !off.contains(&i)), "{what}: without {}", thing.name);
        assert!(off.iter().all(|i| ask.is_broken(*i) || !ask.notices(*i)), "{what}: without {}", thing.name);
        // Nor does the sheet say of all single devices what is not so of this one. The internet is none.
        let own = thing.key.device().and_then(|id| document.devices.get(id.as_str()));
        let is_device = own.is_some_and(|d| d.device_type != nexmap_model::DeviceType::Isp);
        if let Some(said) = tolls.alone().filter(|_| is_device) {
            let takes = ask.dark(&design).max(ask.cut.len());
            let most = usize::from(!said.contains("anything else"));
            assert!(takes <= most && now + later <= most, "{what}: {} takes {takes}, but {said}", thing.name);
        }
        let is_mains = thing.key == Key::Mains;
        assert!(!is_mains || ask.dark(&design) + off.len() >= dark.len(), "{what}");
    }
    let weights = Weights::new(&design, &Default::default()).unwrap();
    assert!(weights.all.iter().all(|w| !off.contains(&w.0)), "{what}: {:?}", weights.all);
    assert!(powered > 0 || dark.is_empty() && open.is_empty(), "{what}");
}

/// A strip, a transfer switch and a UPS with a single device on them: the sheet said that no device takes
/// anything else with it, and right below that one goes dark with the feed.
#[test]
fn what_takes_exactly_one_device_is_not_said_to_take_none() {
    let project = |name: &str, gone: &[&str]| {
        let text = PROJECTS.iter().find(|p| p.0 == name).unwrap().1;
        let document = nexmap_model::load(text.as_bytes()).unwrap().document;
        without(&document, |d| gone.contains(&d.name.as_str()))
    };
    let strip = project("atst", &["PB", "ATS", "N2"]);
    let switch = project("atst", &["N2"]);
    let mut ups = project("atsups", &["PA", "PB", "ATS", "N2", "N3"]);
    let id = ups.devices.iter().find(|d| d.name == "UPS").unwrap().id.clone();
    ups.devices.update(id.as_str(), |d| d.power_feed = Some(nexmap_model::PowerFeed::A));
    for (name, source, document) in [("strip", "PA", strip), ("switch", "ATS", switch), ("ups", "UPS", ups)] {
        agree(&document, name);
        let design = Design::new(&document);
        let own = design.things.iter().find(|t| t.name.as_ref() == source).unwrap();
        assert_eq!(Ask::whole(&design, std::slice::from_ref(&own.key)).unwrap().dark(&design), 1, "{name}");
        let tolls = Tolls::new(&Facts::read(&document));
        assert_eq!(tolls.alone(), Some("No single device takes more than one other with it."), "{name}");
    }
}

/// The second supply was offered the same strip, where both go dark together.
#[test]
fn the_next_cord_goes_on_the_other_feed() {
    use nexmap_rack::cabling::following;
    for (name, text) in PROJECTS.into_iter().filter(|p| ["new1", "atsroom"].contains(&p.0)) {
        let document = nexmap_model::load(text.as_bytes()).unwrap().document;
        let mut asked = 0;
        for cable in document.rack_cables.iter() {
            let feeds = leads(&document);
            let outlet = &cable.b_end;
            let here = feeds.feeds_on(&outlet.device_id);
            let mut alone = document.clone();
            alone.rack_cables = Default::default();
            alone.rack_cables.insert(cable.clone());
            let next = following(&alone, &cable.a_end, outlet);
            let taker = document.devices.get(cable.a_end.device_id.as_str()).unwrap();
            if here == [true; 2] || supplies_of(taker).len() < 2 {
                continue;
            }
            // The lists give the supplies in order, so only the first one has any after it.
            let Some((from, to)) = next.first() else { continue };
            asked += 1;
            assert_eq!(from.device_id, taker.id, "{name}");
            let there = feeds.feeds_on(&to.device_id);
            assert!(there != here && there != [false; 2], "{name}: {} {here:?} {there:?}", taker.name);
        }
        assert!(asked > 0, "{name}");
    }
}
