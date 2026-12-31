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
    cabling::{connect, following},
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

    // What goes dark if a feed fails. Whichever it is, the same units are counted.
    let counted = all.failures.iter().map(|f| f.dark.len() + f.up.len() + f.unknown.len());
    assert!(counted.collect::<BTreeSet<_>>().len() == 1, "{what}: {:?}", all.failures);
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
            // One that has no power, or that goes with a feed, is told everywhere as gear is.
            let waits = report.power.waits_on(&device.id);
            assert!(waits.is_empty() || !both, "{what}: {} waits and has both", device.name);
            for (feed, failure) in Feed::BOTH.into_iter().zip(&all.failures) {
                let goes = !both && !report.power.is_open() && !on[feed.other() as usize];
                let goes = goes && (on[feed as usize] || dark.contains(&device.id));
                // It also goes where the strip it is plugged into trips.
                let taken = !goes && failure.dark.get(&device.id) == Some(&DarkReason::StripTrips);
                assert!(!taken || !failure.tripped.is_empty(), "{what}: {}", device.name);
                assert_eq!(failure.dark.contains_key(&device.id), goes || taken, "{what}: {}", device.name);
                let fate = report.power.fate(&device.id, failure).unwrap();
                assert!(!goes || fate.loses_power, "{what}: {} {}", device.name, fate.text);
                assert!(!goes || report.health.score != Some(100), "{what}: the score");
            }
        }
        assert_eq!(report.power.drawn, drawn, "{what}: the cords that are drawn");
    }

    // No list has a cord planned in nothing.
    let rows = nexmap_rack::schedules::power_cord_rows(document, nexmap_rack::schedules::Scope::All);
    for row in &rows {
        assert!(row.cord != "planned" || !row.outlet.is_empty(), "{what}: {row:?}");
    }
    // An outlet that is planned for one thing is never offered to another, and none is where the
    // lists say that there is no free one.
    for cable in document.rack_cables.iter() {
        for (from, to) in following(document, &cable.a_end, &cable.b_end) {
            let [from, to] = if leads(document).inputs_of(&to.device_id).is_empty()
                && document.devices.get(to.device_id.as_str()).is_some_and(|d| !is_pdu(d) && !is_rack_ups(d))
            {
                [to, from]
            } else {
                [from, to]
            };
            for power in all.racks.iter().map(|r| &r.power) {
                for cord in power.cords.iter().chain(power.into_switches()) {
                    let own = cord.device == from.device_id;
                    let there =
                        |p: &nexmap_rack::power::Plug| p.strip == to.device_id && p.port == to.iface_id;
                    assert!(own || !cord.plug.as_ref().is_some_and(there), "{what}: {to:?} is planned");
                    let unit = document.devices.get(cord.device.as_str()).unwrap();
                    let is_it = own
                        && cord
                            .supply
                            .as_ref()
                            .is_some_and(|s| unit.ports_of(s).any(|p| p.id == from.iface_id));
                    assert!(!is_it || !power.finds_no_outlet(cord), "{what}: {from:?} finds none");
                }
            }
        }
    }

    // A cord that nobody has drawn yet is planned where the cable tool offers it.
    for cable in document.rack_cables.iter() {
        for (a, b) in [(&cable.a_end, &cable.b_end), (&cable.b_end, &cable.a_end)] {
            let Some(unit) = document.devices.get(a.device_id.as_str()) else { continue };
            let is_inlet =
                |s: &nexmap_rack::parts::Supply| unit.ports_of(&s.part.id).any(|p| p.id == a.iface_id);
            let power = unit.rack_id.as_ref().and_then(|r| all.racks.iter().find(|report| report.rack == *r));
            let Some(power) = power.map(|r| &r.power).filter(|_| {
                (unit.power_feed == Some(nexmap_model::PowerFeed::Both) || is_transfer_switch(unit))
                    && supplies_of(unit).iter().any(is_inlet)
            }) else {
                continue;
            };
            for (from, to) in following(document, a, b) {
                let part = unit.interface(from.iface_id.as_str()).and_then(|p| p.part_id.clone()).unwrap();
                let cord = power.cord_in(&unit.id, &part).unwrap();
                let offered = leads(document).feeds_on(&to.device_id);
                let is_same = offered == [true; 2] || offered == Feed::BOTH.map(|f| f == cord.feed);
                assert!(is_same, "{what}: {} is planned on {} and offered {to:?}", unit.name, cord.feed);
                let planned = power.outlet_for(cord).map(|p| (&p.strip, &p.port));
                let offered = (&to.device_id, &to.iface_id);
                assert_eq!(planned, Some(offered), "{what}: {}, the same outlet", unit.name);
            }
        }
    }

    // The sheet to print says that all is well only where it is.
    let facts = Facts::read(document);
    let tolls = Tolls::new(&facts);
    for feed in Feed::BOTH {
        // The racks count a transfer switch among the gear that goes dark, and the sheet what is on it.
        let is_gear = |id: &Id| document.devices.get(id.as_str()).is_some_and(|d| !is_transfer_switch(d));
        let goes: usize =
            all.racks.iter().map(|r| r.power.dark_if(feed).iter().filter(|i| is_gear(i)).count()).sum();
        let Some(said) = facts.feeds.iter().find(|f| f.name == format!("Feed {feed}")) else {
            // The racks count a UPS in a transfer switch as the feed that somebody chose for it, or as
            // feed A. It fails with the switch, and there is nothing else that could fail as this feed.
            // One that a switch is in is not meant, and what hangs on the UPS is said of the UPS.
            let gives = |d: &&nexmap_model::Device| {
                d.rack_id.is_some()
                    && (is_pdu(d) && !is_transfer_switch(d) || is_rack_ups(d))
                    && feed_of_source(d) == feed
            };
            let failures = &all.failures;
            let recorded = leads(document);
            let switched = |d: &nexmap_model::Device| {
                let inputs = recorded.inputs_of(&d.id);
                is_rack_ups(d) && inputs.iter().any(|(from, _)| is_transfer_switch(from))
            };
            let all: Vec<_> = document.devices.iter().filter(gives).collect();
            let is_known = !all.is_empty() && all.iter().all(|d| switched(d));
            // With nothing on this feed the other one has it all already, and a strip that trips then is
            // on nobody's sheet as this feed.
            let trips = all.is_empty() && !failures[feed as usize].tripped.is_empty();
            if goes > 0 && trips {
                continue;
            }
            assert!(goes == 0 || is_known, "{what}: nothing on the sheet about feed {feed}, {goes} go dark");
            let is_one = |t: usize| all.iter().any(|d| facts.design.things[t].key.device() == Some(&d.id));
            let told = tolls.all.iter().any(|t| is_one(t.thing) && t.how.dark >= goes);
            assert!(told || goes == 0 || tolls.all.len() > 4, "{what}: {goes} go dark with a UPS, unsaid");
            continue;
        };
        let well = said.fine.contains("Everything has the other feed");
        let both = facts.feeds.len() == 2;
        // Where nothing is on a feed it says that, and not that all of it has the other one.
        let nothing = both && said.fine.contains("Nothing hangs on it yet");
        let is_well = both && goes == 0 && open.is_empty() && dark.is_empty();
        if let Some(asked) = said_of(&facts, said) {
            assert_eq!(said.dark, asked, "{what}: feed {feed} beside the Plan");
        }
        assert_eq!(well || nothing, is_well, "{what}: {} {feed} {goes} {:?}", said.fine, all.failures);
        // A transfer switch with one inlet hangs on the feed of that one, as far as anybody has said,
        // and with nothing on it, it is no more than a strip that nothing is on.
        let on = |p: &nexmap_rack::power::RackPower| {
            let direct = p.cords.iter().filter(|c| !p.is_switched(c));
            let gives = |id: &Id| net.leads.iter().any(|l| l.power && Some(l.from) == net.of(id));
            let switches = p.into_switches().iter().filter(|c| gives(&c.device));
            direct.chain(switches).any(|c| c.plug.is_some() && c.feed == feed)
        };
        assert!(!nothing || !all.racks.iter().any(|r| on(&r.power)), "{what}: something is on feed {feed}");
        // Either it is said of the feed, or of the one thing that it is.
        let told = tolls.all.iter().any(|t| said.things.contains(&t.thing) && t.how.dark >= goes);
        let told = told || tolls.wide.iter().any(|w| w.name == said.name && w.how.dark == goes);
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
        let Some(ask) = Ask::new(&design, std::slice::from_ref(&thing.key)) else { continue };
        let (now, later, on) = ask.count(&design);
        assert_eq!(
            now + later + on + ask.unsure(&design) + quiet,
            services,
            "{what}: without {}",
            thing.name
        );
        let named =
            ask.back(&design).into_iter().chain(ask.cut.clone()).chain(ask.cut_people.iter().map(|p| p.1));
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
    assert!(weights.all.iter().all(|w| !off.contains(&w.thing)), "{what}: {:?}", weights.all);
    assert!(powered > 0 || dark.is_empty() && open.is_empty(), "{what}");
}

/// How many machines the Plan says to stop with all that gives a feed.
fn said_of(facts: &Facts, feed: &nexmap_export::onesheet::read::Together) -> Option<usize> {
    let design = &facts.design;
    let keys: Vec<Key> = feed.things.iter().map(|t| design.things[*t].key.clone()).collect();
    let ask = Ask::new(design, &keys)?;
    let stops = |t: &usize| {
        matches!(design.things[*t].is, Is::Machine(_))
            && !design.is_off(*t)
            && !design.is_planned(*t)
            && ask.end(*t).is_finite()
    };
    Some((0..design.things.len()).filter(stops).count())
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
        assert_eq!(Ask::new(&design, std::slice::from_ref(&own.key)).unwrap().dark(&design), 1, "{name}");
        let tolls = Tolls::new(&Facts::read(&document));
        assert_eq!(tolls.alone(), Some("No single device takes more than one other with it."), "{name}");
    }
}

/// A rack with strips, gear and one server set to both feeds with so many supplies.
fn half_cabled(sources: &[(&str, Feed)], supplies: usize) -> (Document, Id) {
    use nexmap_rack::{catalogue::gear, placement::mount_new};
    let mut document = Document::new("Half cabled");
    let rack = nexmap_model::Rack::new("R1", 24);
    let rack_id = rack.id.clone();
    document.racks.insert(rack);
    let mut add = |key: &str, ru| {
        let made = gear(key).unwrap();
        mount_new(&mut document, made, rack_id.as_str(), &made.slot(ru, 1)).unwrap()
    };
    let server = add("server-1u", 3);
    let made: Vec<Id> = (0i32..).zip(sources).map(|(n, (key, _))| add(key, 8 + 3 * n)).collect();
    for (id, (key, feed)) in made.iter().zip(sources) {
        document.devices.update(id.as_str(), |d| {
            (d.name, d.power_feed) = (format!("{key} {feed}"), Some((*feed).into()));
            // A UPS from the library says nothing of its outlets.
            if *key == "ups-1u" {
                for n in 1..=4 {
                    let kind = Some("C13 outlet".into());
                    d.interfaces.push(nexmap_model::Interface {
                        kind,
                        ..nexmap_model::Interface::new(format!("C13-{n}"))
                    });
                }
            }
        });
    }
    document.devices.update(server.as_str(), |d| {
        d.name = "Server".into();
        let one = d.parts.iter().find(|p| p.kind == nexmap_model::PartKind::Supply).unwrap().clone();
        let port = d.ports_of(&one.id).next().unwrap().clone();
        let own: Vec<Id> = supplies_of(d).iter().map(|s| s.part.id.clone()).collect();
        d.parts.retain(|p| !own.contains(&p.id));
        d.interfaces.retain(|p| p.part_id.as_ref().is_none_or(|id| !own.contains(id)));
        for n in 1..=supplies {
            let id = Id::from(format!("psu{n}").as_str());
            d.parts.push(nexmap_model::DevicePart {
                id: id.clone(),
                name: Some(format!("PSU {n}")),
                ..one.clone()
            });
            let name = format!("PSU {n}");
            d.interfaces.push(nexmap_model::Interface {
                id: id.clone(),
                name,
                part_id: Some(id),
                ..port.clone()
            });
        }
        d.power_feed = Some(nexmap_model::PowerFeed::Both);
    });
    (document, server)
}

/// Draws the cord of a supply to the first free outlet of a source.
fn draw(
    document: &mut Document,
    server: &Id,
    psu: usize,
    source: &str,
) -> (nexmap_model::PortRef, nexmap_model::PortRef) {
    let end =
        |device: &Id, port: &Id| nexmap_model::PortRef { device_id: device.clone(), iface_id: port.clone() };
    let used = nexmap_rack::cabling::used_ports(document);
    let to = document.devices.iter().find(|d| d.name == source).unwrap();
    let mut free =
        to.interfaces.iter().filter(|p| nexmap_rack::power::is_outlet(to, p)).map(|p| end(&to.id, &p.id));
    let (from, to) =
        (end(server, &format!("psu{psu}").as_str().into()), free.find(|p| !used.contains(p)).unwrap());
    connect(document, from.clone(), to.clone(), "#2563eb", Default::default()).unwrap();
    (from, to)
}

/// As the app does it, with what goes with every edit.
fn edit(document: &mut Document, change: impl FnOnce(&mut Document)) {
    let before = document.clone();
    change(document);
    nexmap_rack::power::keep_feeds(&before, document);
}

/// The feeds of the supplies, and what the rack says when either fails.
fn told(document: &Document, server: &Id) -> (String, [String; 2]) {
    let all = analyse(document, Focus::default());
    let power = &all.racks[0].power;
    let device = document.devices.get(server.as_str()).unwrap();
    let feed = |s: &nexmap_rack::parts::Supply| {
        let cord = power.cord_in(server, &s.part.id).unwrap();
        let mark = if cord.drawn {
            ""
        } else if cord.plug.is_some() {
            "?"
        } else {
            "-"
        };
        format!("{}{mark}", power.feed_label(cord))
    };
    let feeds = supplies_of(device).iter().map(feed).collect::<Vec<_>>().join(" ");
    (feeds, [0, 1].map(|f| power.fate(server, &all.failures[f]).unwrap().text))
}

/// Where the lists have the cords of a unit, feed A last as it is the one that fails here.
fn listed(document: &Document, name: &str) -> Vec<String> {
    let rows = nexmap_rack::schedules::power_cord_rows(document, nexmap_rack::schedules::Scope::All);
    let mut out: Vec<_> = rows.into_iter().filter(|r| r.device == name).map(|r| (r.feed, r.strip)).collect();
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out.into_iter().map(|(_, strip)| strip).collect()
}

/// With PSU 1 drawn to feed B, PSU 2 counted there as well: "all its cords are on feed B", while
/// the cable tool offered it feed A.
#[test]
fn a_cord_that_is_not_drawn_is_planned_on_the_feed_the_others_do_not_use() {
    let both = [("pdu-1u", Feed::A), ("pdu-1u", Feed::B)];
    for (supplies, drawn, feeds) in [
        (2, &[(1, "A")][..], "A B?"),
        (2, &[(1, "B")], "B A?"),
        (2, &[(2, "A")], "B? A"),
        (2, &[(2, "B")], "A? B"),
        (3, &[(1, "B")], "B A? B?"),
        (3, &[(1, "B"), (3, "B")], "B A? B"),
        (4, &[(1, "B"), (2, "B")], "B B A? A?"),
        (4, &[(1, "A"), (2, "B")], "A B A? B?"),
        (4, &[(3, "B")], "A? B? B A?"),
        // What is drawn stands, also where it is no good.
        (2, &[(1, "B"), (2, "B")], "B B"),
    ] {
        let (mut document, server) = half_cabled(&both, supplies);
        let mut last = None;
        for (psu, feed) in drawn {
            last = Some(draw(&mut document, &server, *psu, &format!("pdu-1u {feed}")));
        }
        let what = format!("{supplies} supplies, {drawn:?}");
        agree(&document, &what);
        let (said, fates) = told(&document, &server);
        assert_eq!(said, feeds, "{what}");
        let lone = !feeds.contains('A');
        assert_eq!(fates[1].contains("all its cords are on feed B"), lone, "{what}: {fates:?}");
        assert!(fates[0].starts_with("stays up"), "{what}: {fates:?}");
        let score = analyse(&document, Focus::default()).racks[0].health.score;
        // Three can never be even.
        assert!(supplies == 3 || (score == Some(100)) != lone, "{what}: {score:?}");
        // Every one that is planned is offered, and taking the offers makes the plan true.
        let (a, b) = last.unwrap();
        let next = following(&document, &a, &b);
        assert_eq!(next.len(), feeds.matches('?').count(), "{what}: {next:?}");
        for (a, b) in next {
            connect(&mut document, a, b, "#2563eb", Default::default()).unwrap();
        }
        assert_eq!(told(&document, &server).0, feeds.replace('?', ""), "{what}");
    }
}

#[test]
fn where_the_other_feed_has_no_outlet_a_cord_that_is_not_drawn_has_no_power() {
    // No strip on the other feed.
    let (mut document, server) = half_cabled(&[("pdu-1u", Feed::B)], 2);
    let (a, b) = draw(&mut document, &server, 1, "pdu-1u B");
    agree(&document, "no strip on A");
    let (said, fates) = told(&document, &server);
    assert_eq!((said.as_str(), fates[1].as_str()), ("B A-", "loses power: no PDU on feed A"));
    assert_eq!(listed(&document, "Server"), ["pdu-1u B", "no strip on feed A"]);
    assert_eq!(following(&document, &a, &b), []);
    // A strip that is full.
    let (mut document, server) = half_cabled(&[("pdu-1u", Feed::A), ("pdu-1u", Feed::B)], 2);
    let strip = document.devices.iter().find(|d| d.name == "pdu-1u A").unwrap().id.clone();
    document.devices.update(strip.as_str(), |d| {
        let out: Vec<bool> = d.interfaces.iter().map(|p| nexmap_rack::power::is_outlet(d, p)).collect();
        let mut out = out.into_iter();
        d.interfaces.retain(|_| out.next() == Some(false));
        d.interfaces.push(nexmap_model::Interface {
            kind: Some("C13 outlet".into()),
            ..nexmap_model::Interface::new("C13-1")
        });
    });
    let mut other = document.devices.get(server.as_str()).unwrap().clone();
    (other.id, other.name, other.ru) = ("other".into(), "Other".into(), Some(1));
    document.devices.insert(other);
    draw(&mut document, &"other".into(), 1, "pdu-1u A");
    let (a, b) = draw(&mut document, &server, 1, "pdu-1u B");
    agree(&document, "a full strip on A");
    let (said, fates) = told(&document, &server);
    assert_eq!((said.as_str(), fates[1].as_str()), ("B A-", "loses power: no free outlet on feed A"));
    assert_eq!(listed(&document, "Server"), ["pdu-1u B", "no free outlet"]);
    assert_eq!(following(&document, &a, &b), []);
}

#[test]
fn half_a_pair_of_cords_goes_with_a_transfer_switch_and_a_ups_as_well() {
    // In a transfer switch it is on both feeds, and the other one is in a strip.
    let sources = [("pdu-1u", Feed::A), ("pdu-1u", Feed::B), ("transfer", Feed::A)];
    for (psu, feeds) in [(1, "A and B B?"), (2, "A? A and B")] {
        let (mut document, server) = half_cabled(&sources, 2);
        let (a, b) = draw(&mut document, &server, psu, "transfer A");
        agree(&document, "a transfer switch");
        let (said, fates) = told(&document, &server);
        assert_eq!(said, feeds);
        assert!(fates.iter().all(|f| f.starts_with("stays up")), "{fates:?}");
        assert_eq!(following(&document, &a, &b).len(), 1);
    }
    let (mut document, server) = half_cabled(&[("ups-1u", Feed::B), ("pdu-1u", Feed::A)], 2);
    let (a, b) = draw(&mut document, &server, 1, "ups-1u B");
    agree(&document, "a UPS and a strip");
    assert_eq!(told(&document, &server).0, "B A?");
    assert_eq!(following(&document, &a, &b).len(), 1);
    let (mut document, server) = half_cabled(&[("ups-1u", Feed::A), ("ups-1u", Feed::B)], 2);
    draw(&mut document, &server, 1, "ups-1u B");
    agree(&document, "two UPS");
    assert_eq!(told(&document, &server).0, "B A?");
}

/// A cord that is pulled stays on its feed in the count. That must not put it on one feed with the
/// next one that is drawn.
#[test]
fn a_cord_drawn_anew_after_a_wrong_one_was_pulled_is_not_alone_on_its_feed() {
    let (mut document, server) = half_cabled(&[("pdu-1u", Feed::A), ("pdu-1u", Feed::B)], 2);
    let pull = |document: &mut Document| {
        let id = document.rack_cables.ids().next().unwrap().clone();
        edit(document, |d| drop(d.rack_cables.remove(id.as_str())));
    };
    edit(&mut document, |d| drop(draw(d, &server, 1, "pdu-1u B")));
    pull(&mut document);
    assert_eq!(told(&document, &server).0, "B? A?");
    edit(&mut document, |d| drop(draw(d, &server, 2, "pdu-1u B")));
    assert_eq!(told(&document, &server).0, "A? B");
    agree(&document, "drawn anew");
    // Both on one feed, and one of them pulled: that solves nothing, so it says so as before.
    edit(&mut document, |d| drop(draw(d, &server, 1, "pdu-1u B")));
    assert_eq!(told(&document, &server).0, "B B");
    pull(&mut document);
    let (said, fates) = told(&document, &server);
    assert_eq!(said.replace('?', ""), "B B");
    assert!(fates[1].contains("all its cords are on feed B"), "{fates:?}");
}

/// The second supply was offered the same strip, where both go dark together.
#[test]
fn the_next_cord_goes_on_the_other_feed() {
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

/// Servers with two supplies and a transfer switch, on two strips with so many outlets.
fn crowded(servers: i32, outlets: [usize; 2]) -> (Document, Id) {
    use nexmap_rack::{catalogue::gear, placement::mount_new};
    let mut document = Document::new("Crowded");
    let rack = nexmap_model::Rack::new("R1", 42);
    let rack_id = rack.id.clone();
    document.racks.insert(rack);
    let mut add = |key: &str, ru, name: String, feed: nexmap_model::PowerFeed| {
        let made = gear(key).unwrap();
        let id = mount_new(&mut document, made, rack_id.as_str(), &made.slot(ru, 1)).unwrap();
        document.devices.update(id.as_str(), |d| (d.name, d.power_feed) = (name, Some(feed)));
        id
    };
    use nexmap_model::PowerFeed::{A, B, Both};
    let strips = [add("pdu-1u", 1, "PA".into(), A), add("pdu-1u", 2, "PB".into(), B)];
    let switch = add("transfer", 3, "ATS".into(), Both);
    for n in 0..servers {
        add("server-1u", 4 + n, format!("S{}", n + 1), Both);
    }
    for (strip, count) in strips.iter().zip(outlets) {
        document.devices.update(strip.as_str(), |d| {
            let is_out: Vec<bool> =
                d.interfaces.iter().map(|p| nexmap_rack::power::is_outlet(d, p)).collect();
            let mut is_out = is_out.into_iter();
            d.interfaces.retain(|_| is_out.next() == Some(false));
            for n in 1..=count {
                let kind = Some("C13 outlet".into());
                d.interfaces.push(nexmap_model::Interface {
                    kind,
                    ..nexmap_model::Interface::new(format!("C13-{n}"))
                });
            }
        });
    }
    (document, switch)
}

/// The rows of a unit in the list of cords: feed, strip, outlet and whether it is drawn.
fn cords_of(document: &Document, name: &str) -> Vec<String> {
    let rows = nexmap_rack::schedules::power_cord_rows(document, nexmap_rack::schedules::Scope::All);
    let own = rows.into_iter().filter(|r| r.device == name);
    let mut out: Vec<_> =
        own.map(|r| [&r.feed, &r.strip, &r.outlet, r.cord].join(" ").trim().to_owned()).collect();
    out.sort();
    out
}

/// With all outlets taken by servers, its inputs were planned in nothing, and it was said to go on.
#[test]
fn a_transfer_switch_that_finds_no_outlet_is_said_to_have_none() {
    let none = |feed| format!("{feed} no free outlet");
    // The outlets of the strips, the rows of the switch, and what it does when either feed fails.
    for (outlets, rows, fates) in [
        ([9, 9], ["A PA C13-9 planned".into(), "B PB C13-9 planned".into()], ["goes on", "goes on"]),
        ([8, 8], [none("A"), none("B")], ["no power now", "no power now"]),
        ([9, 8], ["A PA C13-9 planned".into(), none("B")], ["no free outlet on feed B", "carries"]),
        ([8, 9], [none("A"), "B PB C13-9 planned".into()], ["carries", "no free outlet on feed A"]),
    ] {
        let (document, switch) = crowded(8, outlets);
        let what = format!("{outlets:?}");
        in_every_state(&document, &what);
        assert_eq!(cords_of(&document, "ATS"), rows, "{what}");
        let all = analyse(&document, Focus::default());
        let report = &all.racks[0];
        for (failure, says) in all.failures.iter().zip(fates) {
            let fate = report.power.fate(&switch, failure).unwrap();
            assert!(fate.text.contains(says), "{what}: {}", fate.text);
        }
        let well = outlets == [9, 9];
        assert_eq!(report.health.score == Some(100), well, "{what}");
        assert_eq!(report.health.biggest_risk().contains("No risks"), well, "{what}");
        for (feed, count) in Feed::BOTH.into_iter().zip(outlets) {
            let id = format!("pdu-outlets-{}-{feed}", report.rack);
            assert_eq!(all.suggestions.iter().any(|s| s.id == id), count == 8, "{what}: {id}");
            let strip = &report.power.strips.iter().find(|s| s.load.feed == feed && s.name != "ATS").unwrap();
            assert_eq!((strip.outlets_used, strip.outlets), (count, count), "{what}");
        }
        let helps = look(&document, Scope::Racks, &|| false, &mut |_| {}).unwrap();
        let said = format!("{:?} {:?}", helps.lines, helps.notes);
        assert_eq!(said.contains("Nothing goes dark here"), well, "{what}: {said}");
    }
    // One input is drawn, and the strip of the other is full.
    for (strip, rows) in
        [("PA", ["A PA C13-1 drawn".into(), none("B")]), ("PB", [none("A"), "B PB C13-1 drawn".into()])]
    {
        let (mut document, switch) = crowded(8, [9, 9]);
        let taken = if strip == "PA" { "PB" } else { "PA" };
        let id = document.devices.iter().find(|d| d.name == taken).unwrap().id.clone();
        document.devices.update(id.as_str(), |d| drop(d.interfaces.pop()));
        let end = |name: &str, out: bool| {
            let device = document.devices.iter().find(|d| d.name == name).unwrap();
            let is = |p: &&nexmap_model::Interface| nexmap_rack::power::is_outlet(device, p) == out;
            let port = device.interfaces.iter().find(is).unwrap();
            nexmap_model::PortRef { device_id: device.id.clone(), iface_id: port.id.clone() }
        };
        let (from, to) = (end("ATS", false), end(strip, true));
        connect(&mut document, from.clone(), to.clone(), "#2563eb", Default::default()).unwrap();
        in_every_state(&document, strip);
        assert_eq!(cords_of(&document, "ATS"), rows, "{strip}");
        assert_eq!(following(&document, &from, &to), [], "{strip}");
        let left = nexmap_rack::cabling::left_without(&document, &from, &to).unwrap();
        assert_eq!((left.0.device_id, left.1.to_string()), (switch, taken[1..].into()));
        // With an outlet free it is only not plugged in yet, and that is offered.
        document.devices.update(id.as_str(), |d| {
            d.interfaces.push(nexmap_model::Interface {
                kind: Some("C13 outlet".into()),
                ..nexmap_model::Interface::new("C13-9")
            });
        });
        assert!(cords_of(&document, "ATS").iter().any(|r| r.contains("not plugged in")), "{strip}");
        assert_eq!(following(&document, &from, &to).len(), 1, "{strip}");
    }
}

/// Nine servers on strips of eight: the last one has no outlet, and was offered that of another.
#[test]
fn nothing_is_offered_where_the_list_says_that_no_outlet_is_free() {
    let (document, switch) = crowded(9, [8, 8]);
    let document = without(&document, |d| d.id == switch);
    in_every_state(&document, "nine");
    assert_eq!(cords_of(&document, "S1"), ["A no free outlet", "B no free outlet"]);
    let server = document.devices.iter().find(|d| d.name == "S1").unwrap();
    let inlet = server.ports_of(&supplies_of(server)[0].part.id).next().unwrap().id.clone();
    let strip = document.devices.iter().find(|d| d.name == "PA").unwrap();
    let outlet =
        strip.interfaces.iter().find(|p| nexmap_rack::power::is_outlet(strip, p)).unwrap().id.clone();
    let from = nexmap_model::PortRef { device_id: server.id.clone(), iface_id: inlet };
    let to = nexmap_model::PortRef { device_id: strip.id.clone(), iface_id: outlet };
    let mut document = document.clone();
    connect(&mut document, from.clone(), to.clone(), "#2563eb", Default::default()).unwrap();
    agree(&document, "nine, one drawn");
    assert_eq!(cords_of(&document, "S1"), ["A PA C13-1 drawn", "B no free outlet"]);
    assert_eq!(following(&document, &from, &to), []);
    let left = nexmap_rack::cabling::left_without(&document, &from, &to).unwrap();
    assert_eq!((left.0.device_id, left.1), (from.device_id, Feed::B));
}

/// Outlets of the kind `C13`, as the catalogue makes them, were left out of a safe copy, and with
/// them the cords.
#[test]
fn a_safe_copy_says_the_same_about_power() {
    let short = |document: &Document| {
        let mut document = document.clone();
        for id in document.devices.iter().map(|d| d.id.clone()).collect::<Vec<_>>() {
            document.devices.update(id.as_str(), |d| {
                for port in &mut d.interfaces {
                    let kind = port.kind.take().map(|k| k.replace(" outlet", "").replace(" inlet", ""));
                    port.kind = kind;
                }
            });
        }
        document
    };
    let said = |document: &Document| {
        let all = analyse(document, Focus::default());
        let parts = |r: &nexmap_rack::RackReport| {
            let parts: Vec<_> = r.health.parts.iter().map(nexmap_rack::health::PartScore::percent).collect();
            (r.health.score, parts)
        };
        (all.racks.iter().map(parts).collect::<Vec<_>>(), document.rack_cables.len())
    };
    for (name, json) in PROJECTS {
        let document = nexmap_model::load(json.as_bytes()).unwrap().document;
        for document in [short(&document), document] {
            let copy = nexmap_plan::redact::redact(&document, Default::default()).document;
            assert_eq!(said(&copy), said(&document), "{name}");
        }
    }
}
