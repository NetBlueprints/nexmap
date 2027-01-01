//! A design that nobody has built yet, and times that nobody knows: what the papers say.

#![allow(clippy::unwrap_used)]

use nexmap_engine::LengthUnit;
use nexmap_export::{
    Export, Stamp, csv,
    diagram::DiagramOptions,
    document,
    onesheet::{
        self, SheetOptions,
        read::Facts,
        stops::{self, State, Stops},
    },
    services::{self, PlanOptions},
    viewer,
};
use nexmap_model::*;
use nexmap_rack::schedules::Scope;
use nexmap_running::{
    examples, lasts,
    net::{self, Net},
    plan::{Ask, Design, Key, Weights, advice},
    samples,
    tale::{Mishap, Tale, words},
};

fn all_of_it(document: &Document, status: Lifecycle) -> Document {
    let mut out = document.clone();
    for id in document.devices.ids() {
        out.devices.update(id.as_str(), |d| d.status = Some(status.clone()));
    }
    for id in document.services.ids() {
        out.services.update(id.as_str(), |s| s.status = Some(status.clone()));
    }
    out
}

/// What the Sheet says of what stops, with all of its numbers, and of each battery.
fn sheet(document: &Document) -> (String, Vec<String>) {
    let facts = Facts::read(document);
    let mut tolls = stops::weigh(&facts);
    tolls.planned = None;
    let cuts = (0..facts.batteries.len()).map(|b| stops::cut_words(&facts, b)).collect();
    (format!("{tolls:?}"), cuts)
}

#[test]
fn the_sheet_of_a_plan_says_what_will_stop() {
    const ALL: &str =
        "No device here is in use yet. This is how it will be once all that is planned is built.";
    for document in [examples::home(), examples::office(), samples::home()] {
        let (used, planned) =
            (all_of_it(&document, Lifecycle::Active), all_of_it(&document, Lifecycle::Planned));
        assert_eq!(sheet(&used), sheet(&planned));
        let text = |export: Export| String::from_utf8(export.bytes).unwrap();
        let stamp = || Stamp::from("2026-01-02");
        let (paper, plan) =
            (text(document::markdown(&used, stamp())), text(document::markdown(&planned, stamp())));
        assert!(!paper.contains(ALL) && plan.contains(ALL));
        let page = |d| text(viewer::html(d, &DiagramOptions::default()));
        assert!(!page(&used).contains(ALL) && page(&planned).contains(ALL));
    }
}

/// With one device in use the rest keeps nothing going, and nothing says so without a word on it.
#[test]
fn what_is_not_counted_is_said_where_nothing_seems_to_hang_on_anything() {
    let mut document = all_of_it(&examples::office(), Lifecycle::Planned);
    let switch = document.devices.iter().find(|d| d.device_type == DeviceType::Switch).unwrap().id.clone();
    document.devices.update(switch.as_str(), |d| d.status = None);
    let words = Design::new(&document).planned_words().unwrap();
    assert!(words.ends_with(" planned devices are not counted."), "{words}");
    let text = |export: Export| String::from_utf8(export.bytes).unwrap();
    for made in [
        text(document::markdown(&document, Stamp::from("2026-01-02"))),
        text(viewer::html(&document, &DiagramOptions::default())),
    ] {
        assert!(made.contains(&words));
    }
    assert_eq!(stops::weigh(&Facts::read(&document)).planned, Some(words));
}

/// The Sheet draws nothing planned as stopped, and has nothing planned go on in a power cut. Beside the
/// numbers of Health, which count what is planned, that is said.
#[test]
fn the_papers_of_a_design_that_is_planned_in_part_agree() {
    const HERE: &str = "count here as well. Lifelines leaves them out until they are in use.";
    let whole = examples::office();
    let text = |d: &Document| {
        let made = document::markdown(d, Stamp::from("2026-01-02"));
        String::from_utf8(made.bytes).unwrap()
    };
    let mut document = whole.clone();
    let ids: Vec<Id> = document.devices.ids().cloned().collect();
    for id in ids.iter().step_by(3) {
        document.devices.update(id.as_str(), |d| d.status = Some(Lifecycle::Planned));
    }
    let facts = Facts::read(&document);
    let design = &facts.design;
    let planned: Vec<usize> = (0..design.things.len()).filter(|i| design.is_planned(*i)).collect();
    let mut would = 0;
    for thing in &design.things {
        let stops = Stops::new(&facts, std::slice::from_ref(&thing.key)).unwrap();
        for i in planned.iter().filter(|i| !stops.ask.is_broken(**i)) {
            would += usize::from(stops.ask.end(*i).is_finite());
            assert!(!matches!(stops.state(*i), State::Off | State::Later(_)), "{}", thing.name);
        }
    }
    assert!(planned.len() > 3 && would > 10, "{} {would}", planned.len());
    let cut = |d: &Document| stops::cut_words(&Facts::read(d), 0);
    assert!(cut(&whole).contains("Switch 1, Switch 2, Firewall"), "{}", cut(&whole));
    for i in &planned {
        assert!(!cut(&document).contains(&*design.things[*i].name), "{}", cut(&document));
    }
    assert!(text(&document).contains(HERE) && !text(&whole).contains(HERE));
    assert!(!text(&all_of_it(&whole, Lifecycle::Planned)).contains(HERE));
}

/// The text without the fonts and pictures in it, where any number can stand by chance.
fn without_data(text: &str) -> String {
    let mut parts = text.split("base64,");
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |all, part| {
        all + part.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || "+/=".contains(c))
    })
}

/// Without the ids, as those that are drawn at random can spell "NaN" by chance.
fn without_ids(text: &str, document: &Document) -> String {
    fn read(value: &serde_json::Value, ids: &mut Vec<String>) {
        if let Some(fields) = value.as_object() {
            ids.extend(fields.get("id").and_then(|id| id.as_str()).map(str::to_owned));
            fields.values().for_each(|own| read(own, ids));
        }
        value.as_array().into_iter().flatten().for_each(|own| read(own, ids));
    }
    let mut ids = Vec::new();
    read(&serde_json::to_value(document).unwrap(), &mut ids);
    // The others are words that somebody chose.
    let drawn = ids.iter().filter(|id| id.len() == Id::new().as_str().len());
    drawn.fold(text.to_owned(), |text, id| text.replace(id.as_str(), "id"))
}

/// Every number in a text that is said to be a time, as minutes.
fn times(text: &str) -> Vec<(f64, String)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find(|c: char| c.is_ascii_digit()).map(|i| i + from) {
        let end = text[at..].find(|c: char| !c.is_ascii_digit() && c != '.').map_or(text.len(), |i| i + at);
        let number = text[at..end].trim_end_matches('.').parse::<f64>().unwrap_or(0.);
        let unit = text[end..].trim_start_matches([' ', '\u{a0}']);
        let word: String = unit.chars().take_while(|c| c.is_alphabetic()).collect();
        let minutes = match word.as_str() {
            "h" | "hour" | "hours" => Some(60.),
            "min" | "minute" | "minutes" => Some(1.),
            _ => None,
        };
        let around: String = text[at..].chars().take(60).collect();
        out.extend(minutes.map(|m| (number * m, around)));
        from = end;
    }
    out
}

/// A UPS of which nobody has written down what it holds lasts for a time that nobody knows. Inside
/// that is a number, and it must never get out: neither where somebody asks nor into any file.
#[test]
fn no_time_that_nobody_knows_is_ever_told_as_a_number() {
    assert_eq!(
        times("after 16666667 hours, 12.5 min").iter().map(|t| t.0).collect::<Vec<_>>(),
        [1000000020., 12.5]
    );
    let mut seen = 0;
    for (known, document) in [
        (0, examples::office()),
        (1, examples::office()),
        (0, examples::home()),
        (1, examples::home()),
        (0, samples::home()),
    ] {
        for status in [Lifecycle::Active, Lifecycle::Planned] {
            let mut document = all_of_it(&document, status);
            // One more UPS, so that one can be known and another not.
            let layer = document.layers.at(0).unwrap().id.clone();
            let mut more = Device::new(DeviceType::Ups, 0., 0., layer.clone());
            more.name = "Second UPS".into();
            let host = Device { name: "Far host".into(), ..Device::new(DeviceType::Server, 0., 0., layer) };
            document.plugs.insert(Plug::new(host.id.clone(), Some(more.id.clone())));
            document.services.insert(Service {
                runs_on: vec![Target::device(host.id.clone())],
                ..Service::new("Far service")
            });
            document.devices.insert(more);
            document.devices.insert(host);
            let is_ups = |d: &&Device| d.device_type == DeviceType::Ups;
            let all: Vec<Id> = document.devices.iter().filter(is_ups).map(|d| d.id.clone()).collect();
            for (n, id) in all.iter().enumerate() {
                document.devices.update(id.as_str(), |d| d.battery_wh = (n < known).then_some(300.));
            }
            let mut texts: Vec<(String, String)> = Vec::new();
            let design = Design::new(&document);
            let facts = Facts::read(&document);
            for (i, thing) in design.things.iter().enumerate() {
                let mut own = vec![design.battery_words(i).0];
                own.extend(design.battery_words(i).1);
                own.extend(design.lasts(i).map(|l| l.short()));
                if let Some(ask) = Ask::new(&design, std::slice::from_ref(&thing.key)) {
                    own.push(ask.sentence(&design));
                    own.extend(ask.timing(&design));
                    own.extend(ask.notes(&design));
                    own.extend(advice(&design, &ask));
                    let ends = ask.ends.iter().filter(|e| e.is_finite());
                    own.extend(ends.flat_map(|e| [lasts::short(*e), lasts::after(*e)]));
                }
                own.extend(Stops::new(&facts, std::slice::from_ref(&thing.key)).map(|s| s.words(&facts).1));
                texts.push((format!("the Plan, {}", thing.name), own.join("\n")));
            }
            let net = Net::new(&document);
            let tale = Tale::happen(&net, Mishap::Outage, 0., &Tale::calm(&net));
            for clock in [0., 2., 20., 200., 1e6] {
                let said = words(&net, &tale, clock);
                texts.push((format!("Rooms at {clock}"), format!("{} {}", said.what, said.then)));
            }
            assert!(Weights::new(&design, &Default::default()).is_some());
            let mut add = |name: &str, export: Export| {
                let text = without_data(&String::from_utf8_lossy(&export.bytes));
                texts.push((name.to_owned(), without_ids(&text, &document)));
            };
            let diagram = DiagramOptions::default();
            add("documentation.md", document::markdown(&document, Stamp::from("2026-01-02")));
            add("documentation.html", document::html(&document, &diagram));
            add("services.csv", services::table(&document));
            add("services.svg", services::svg(&document, &PlanOptions::default()));
            add("sheet.svg", onesheet::svg(&document, &SheetOptions::default()));
            add("page.html", viewer::html(&document, &diagram));
            add("power sources", csv::power_sources(&document, Scope::All));
            add("power cords", csv::power_cords(&document, Scope::All));
            add("parts", csv::bill_of_materials(&document, Scope::All, LengthUnit::Metres));
            for (name, text) in &texts {
                for inner in ["1000000000", "16666667", "999999999", "NaN"] {
                    assert!(!text.contains(inner), "{name}: {inner}");
                }
                for (minutes, around) in times(text) {
                    seen += 1;
                    assert!(minutes < 60. * 24. * 40., "{name}: {around}");
                }
            }
        }
    }
    assert!(seen > 20, "no times found: {seen}");
}

/// Gear in one rack: a strip or a server, its feed, and its status.
fn in_a_rack(gear: &[(&str, bool, PowerFeed, Lifecycle)]) -> Document {
    let mut document = Document::new("Rack");
    let layer = document.layers.at(0).unwrap().id.clone();
    let rack = Rack::new("Rack 1", 42);
    for (n, (name, is_strip, feed, status)) in gear.iter().enumerate() {
        let kind = if *is_strip { DeviceType::Ups } else { DeviceType::Server };
        let mut own = Device::new(kind, 0., 0., layer.clone());
        (own.id, own.name, own.status) = ((*name).into(), (*name).into(), Some(status.clone()));
        (own.rack_id, own.ru, own.power_feed) =
            (Some(rack.id.clone()), Some(3 * n as i32 + 1), Some(feed.clone()));
        own.interfaces = Vec::new();
        if *is_strip {
            own.look = Some("strip".into());
            own.interfaces = (0..8).map(|n| Interface::new(format!("Outlet {n}"))).collect();
        } else {
            own.watts = Some(50.);
        }
        document.devices.insert(own);
    }
    document.racks.insert(rack);
    document
}

/// What the Sheet says of each feed: its name, how many go dark, and the sentence for when no service
/// stops.
fn feeds(document: &Document) -> Vec<(String, usize, String)> {
    let facts = Facts::read(document);
    facts.feeds.iter().map(|f| (f.name.clone(), f.dark, f.fine.clone())).collect()
}

/// A strip that is only planned is no other feed, and the Sheet says of a feed what the Plan says.
#[test]
fn a_feed_goes_by_what_is_in_use() {
    use Lifecycle::{Active, Planned};
    use PowerFeed::{A, B, Both};
    const ONE: &str = "No service stops, but 1 device goes dark.";
    const NONE: &str = "Nothing hangs on it yet.";
    const WELL: &str = "Nothing stops. Everything has the other feed.";
    let said = |gear: &[(&str, bool, PowerFeed, Lifecycle)]| {
        let document = in_a_rack(gear);
        let design = Design::new(&document);
        for (name, dark, _) in feeds(&document) {
            let on = if name == "Feed A" { A } else { B };
            let strips = gear.iter().filter(|g| g.1 && g.2 == on && g.3 == Active);
            let strips: Vec<Key> = strips.map(|g| Key::Device(g.0.into())).collect();
            let ask = Ask::new(&design, &strips).unwrap();
            assert_eq!(ask.dark(&design), dark, "{name}: {}", ask.sentence(&design));
        }
        let all = feeds(&document).into_iter();
        all.map(|(name, dark, fine)| format!("{name}, {dark}: {fine}")).collect::<Vec<_>>()
    };
    let strip = |name, feed, status| (name, true, feed, status);
    let server = |name, feed, status| (name, false, feed, status);
    let (a, b) = (strip("a", A, Active), strip("b", B, Active));
    let both = server("s", Both, Active);
    // The other strip is only planned.
    assert_eq!(said(&[a.clone(), strip("b", B, Planned), both.clone()]), [format!("Feed A, 1: {ONE}")]);
    // Or out of use, or the server is: that hangs on nothing any more.
    let out = Lifecycle::Decommissioned;
    let all = [a.clone(), strip("b", B, out.clone()), both.clone()];
    assert_eq!(said(&all), [format!("Feed A, 1: {ONE}")]);
    assert_eq!(said(&[a.clone(), server("s", Both, out.clone())]), [format!("Feed A, 0: {NONE}")]);
    // Both are there. What is planned on one of them does not hang on it yet.
    let all = [a.clone(), b.clone(), both.clone()];
    assert_eq!(said(&all), [format!("Feed A, 0: {WELL}"), format!("Feed B, 0: {WELL}")]);
    let all = [a.clone(), b.clone(), server("s", A, Active), server("new", Both, Planned)];
    assert_eq!(said(&all), [format!("Feed A, 1: {ONE}"), format!("Feed B, 0: {NONE}")]);
    // Gear in use on a feed that is only planned is off already.
    let all = [strip("a", A, Planned), b, server("s", A, Active)];
    assert_eq!(said(&all), ["Feed B, 0: Nothing more stops, but 1 device has no power even now."]);
    // All of it is a plan: it answers for the finished job.
    let all = [strip("a", A, Planned), strip("b", B, Planned), server("s", Both, Planned)];
    assert_eq!(feeds(&in_a_rack(&all)).len(), 2);
    assert!(feeds(&in_a_rack(&all)).iter().all(|f| f.2 == WELL));
}

/// A cord that somebody has plugged into a planned strip is in nothing yet, though the racks alone
/// would find it another outlet.
#[test]
fn a_cord_in_a_planned_strip_is_in_nothing_yet() {
    use Lifecycle::{Active, Planned};
    use PowerFeed::{A, B, Both};
    let mut document = in_a_rack(&[
        ("a", true, A, Active),
        ("b", true, B, Active),
        ("new", true, B, Planned),
        ("s", false, Both, Active),
    ]);
    let supply = |name: &str, feed: PowerFeed| DevicePart {
        id: name.into(),
        feed: Some(feed),
        ..DevicePart::new(PartKind::Supply)
    };
    document.devices.update("s", |d| {
        d.parts = vec![supply("one", A), supply("two", B)];
        let inlet = |name: &str| Interface {
            id: format!("in {name}").as_str().into(),
            part_id: Some(name.into()),
            kind: Some("C14 inlet".into()),
            ..Interface::new(name)
        };
        d.interfaces = vec![inlet("one"), inlet("two")];
    });
    assert!(feeds(&document).iter().all(|f| f.1 == 0), "{:?}", feeds(&document));
    let cord = |document: &mut Document, inlet: &str, strip: &str, outlet: usize| {
        let port = document.devices.get(strip).unwrap().interfaces[outlet].id.clone();
        let from = PortRef { device_id: "s".into(), iface_id: inlet.into() };
        let to = PortRef { device_id: strip.into(), iface_id: port };
        drop(document.rack_cables.insert(RackCable::new(from, to, "#000000")));
    };
    cord(&mut document, "in two", "new", 0);
    let all = feeds(&document);
    assert_eq!((all[0].1, all[1].1), (1, 0), "{all:?}");
    cord(&mut document, "in one", "new", 1);
    let all = feeds(&document);
    assert!(all.iter().all(|f| f.1 == 0 && f.2.contains("1 device has no power even now")), "{all:?}");
}

/// Outlets are only named where none is left that it could have, and else what is not in use, or nothing.
#[test]
fn why_something_has_no_power_is_true() {
    use Lifecycle::{Active, Decommissioned, Planned};
    use PowerFeed::{A, B, Both};
    let strip = |name, feed, status| (name, true, feed, status);
    let server = |name, feed| (name, false, feed, Active);
    let said = |document: &Document| {
        let design = Design::new(document);
        let own = (0..design.things.len()).filter(|t| design.is_dark(*t));
        // Each by itself says the same as the line for all.
        let own: Vec<String> = own.filter_map(|t| design.off_words(t)).collect();
        (design.without_power().unwrap_or_default(), own)
    };
    for (status, state) in [(Planned, "only planned"), (Decommissioned, "out of use")] {
        let document = in_a_rack(&[strip("a", A, Active), strip("b", B, status), server("fw", B)]);
        let why = format!("no power, because b is {state}.");
        assert_eq!(said(&document), (format!("fw has {why}"), vec![format!("It has {why}")]));
    }
    // There is none on that feed at all.
    let document = in_a_rack(&[strip("a", A, Active), server("fw", B)]);
    assert_eq!(said(&document).0, "fw has no power, because no power strip in its rack is on feed B.");
    // One is there and full, and the other has room.
    let few = |document: &mut Document, name: &str, n: usize| {
        document.devices.update(name, |d| d.interfaces.truncate(n));
    };
    let mut document =
        in_a_rack(&[strip("a", A, Active), strip("b", B, Active), server("one", B), server("two", B)]);
    few(&mut document, "b", 1);
    let (all, own) = said(&document);
    assert!(all.ends_with("has no power, because no outlet on feed B is left for it in its rack."), "{all}");
    assert_eq!(own.len(), 1);
    // No outlet is left anywhere.
    let mut document = in_a_rack(&[
        strip("a", A, Active),
        strip("b", B, Active),
        server("one", Both),
        server("two", Both),
        server("three", A),
        server("four", A),
    ]);
    few(&mut document, "a", 1);
    few(&mut document, "b", 1);
    let (all, own) = said(&document);
    assert!(all.ends_with(" have no power, because no outlet is left for them in their rack."), "{all}");
    assert_eq!(own.len(), 2);
    // The planned one has no room for it either, so that is not the reason.
    let mut document =
        in_a_rack(&[strip("a", A, Active), strip("b", B, Planned), server("one", B), server("two", B)]);
    few(&mut document, "b", 1);
    let all = said(&document).0;
    assert!(all.contains("because b is only planned.") && all.contains("one has no power. "), "{all}");
}

/// Gear that somebody has plugged in by hand keeps no outlet of the racks for itself beside that.
#[test]
fn what_is_plugged_in_by_hand_takes_no_other_outlet() {
    use PowerFeed::{A, B};
    let gear = [
        ("a", true, A, Lifecycle::Active),
        ("b", true, B, Lifecycle::Active),
        ("first", false, A, Lifecycle::Active),
        ("second", false, A, Lifecycle::Active),
    ];
    let mut document = in_a_rack(&gear);
    document.devices.update("a", |d| d.interfaces.truncate(1));
    let dark = |document: &Document| {
        let design = Design::new(document);
        (design.without_power(), (0..design.things.len()).filter(|t| design.is_dark(*t)).count())
    };
    assert_eq!(dark(&document).1, 1);
    // In the wall, or on the other strip: the one outlet on A is for the other of the two.
    for into in [None, Some("b")] {
        for name in ["first", "second"] {
            let mut document = document.clone();
            document.plugs.insert(Plug::new(name.into(), into.map(Id::from)));
            assert_eq!(dark(&document), (None, 0), "{name} in {into:?}");
        }
    }
    // On the strip itself it has that outlet, whoever comes first in the rack.
    for (name, other) in [("first", "second"), ("second", "first")] {
        let mut document = document.clone();
        document.plugs.insert(Plug::new(name.into(), Some("a".into())));
        let words = format!("{other} has no power, because no outlet on feed A is left for it in its rack.");
        assert_eq!(dark(&document), (Some(words), 1));
        // One that is out of use takes none from what is in use.
        document.devices.update(name, |d| d.status = Some(Lifecycle::Decommissioned));
        assert_eq!(dark(&document), (None, 0));
    }
}

/// A feed that is full today and has room on a planned strip: the strip is named, and not the outlets.
/// Rooms says so in its own words.
#[test]
fn a_planned_strip_with_room_is_named_where_the_feed_is_full() {
    use Lifecycle::{Active, Planned};
    use PowerFeed::{A, B};
    for (feed, why) in [
        (B, "because later is only planned"),
        // On the other feed it is no help.
        (A, "because no outlet on feed B is left for it in its rack"),
    ] {
        let mut document = in_a_rack(&[
            ("a", true, A, Active),
            ("one", false, B, Active),
            ("b", true, B, Active),
            ("two", false, B, Active),
            ("later", true, feed.clone(), Planned),
        ]);
        document.devices.update("b", |d| d.interfaces.truncate(1));
        // The planned one is nearer to what has the outlet now.
        document.devices.update("later", |d| d.ru = Some(20));
        document.devices.update("two", |d| d.ru = Some(10));
        let said = Design::new(&document).without_power().unwrap();
        assert!(said.ends_with(&format!("has no power, {why}.")), "{said}");
        let net = nexmap_running::net::Net::new(&document);
        let tale = nexmap_running::tale::Tale::calm(&net);
        let said = nexmap_running::tale::words(&net, &tale, 0.).then;
        let is_full = said.contains("No outlet is left for it in the rack.");
        let is_absent = said.contains("Nothing that is in use in the rack gives it any.");
        assert_eq!((is_full, is_absent), (feed == A, feed == B), "{said}");
    }
}

/// A transfer switch without power says why, planned or in use, and so does gear with two supplies
/// where one feed is full and the other has no strip.
#[test]
fn a_transfer_switch_says_why_it_has_no_power() {
    use Lifecycle::{Active, Planned};
    use PowerFeed::{A, B, Both};
    for status in [Active, Planned] {
        let mut document =
            in_a_rack(&[("a", true, A, Active), ("one", false, A, Active), ("ats", true, A, status.clone())]);
        document.devices.update("a", |d| d.interfaces.truncate(1));
        document.devices.update("ats", |d| d.look = Some("transfer".into()));
        let said = |document: &Document, name: &str| {
            let design = Design::new(document);
            design.off_words(design.at(&Key::Device(name.into())).unwrap())
        };
        let full = Some("It has no power, because no outlet is left for it in its rack.".to_owned());
        assert_eq!(said(&document, "ats"), full, "{status:?}");
        let both = [
            ("a", true, A, Active),
            ("one", false, Both, status.clone()),
            ("two", false, Both, status.clone()),
        ];
        let mut two = in_a_rack(&both);
        two.devices.update("a", |d| d.interfaces.truncate(1));
        assert_eq!([said(&two, "one"), said(&two, "two")].iter().filter(|s| **s == full).count(), 1);
        if status == Planned {
            continue;
        }
        document.devices.update("a", |d| d.status = Some(Planned));
        document.devices.update("one", |d| d.power_feed = Some(B));
        let mut b = document.devices.get("a").unwrap().clone();
        (b.id, b.name, b.status) = ("b".into(), "b".into(), Some(Active));
        (b.ru, b.power_feed) = (Some(30), Some(B));
        document.devices.insert(b);
        let why = "It has no power, because a is only planned.";
        assert_eq!(said(&document, "ats").as_deref(), Some(why));
    }
}

/// Services may stop and devices be cut off for one and the same reason, which is said once. Where they
/// have different ones each has its own.
#[test]
fn one_cause_for_services_and_devices_is_said_once() {
    let mut document = nexmap_running::sizes::small_office();
    let of = |name: &str| document.devices.iter().find(|d| d.name == name).unwrap().id.clone();
    let gear = ["Server", "FW-1", "SW-1"].map(of);
    let layer = document.layers.at(0).unwrap().id.clone();
    for plug in document.plugs.ids().cloned().collect::<Vec<_>>() {
        document.plugs.remove(plug.as_str());
    }
    for name in ["PDU A", "PDU B"] {
        let mut strip = Device::new(DeviceType::Ups, 0., 0., layer.clone());
        (strip.id, strip.name, strip.look) = (name.into(), name.into(), Some("strip".into()));
        (strip.rated_amps, strip.rated_volts) = (Some(1.), Some(120.));
        document.devices.insert(strip);
        for own in &gear {
            document.devices.update(own.as_str(), |d| d.watts = None);
            document.plugs.insert(Plug::new(own.clone(), Some(name.into())));
        }
    }
    let said = |document: &Document| {
        let design = Design::new(document);
        let ask = Ask::new(&design, &[Key::Device("PDU A".into())]).unwrap();
        let (count, words) = ask.open_said(&design).unwrap();
        let (stop, cut) = ask.open_things(&design);
        let services = ask.unsure(&design);
        assert_eq!(count, services + cut.len(), "{words}");
        assert!(stop.len() >= services);
        (services, cut.len(), words)
    };
    let (services, cut, words) = said(&document);
    assert!(services > 2 && cut > 2, "{services} {cut}");
    let both =
        format!("Whether {services} services go on and whether {cut} devices are cut off is not known: ");
    let why = words.strip_prefix(&both).unwrap_or_else(|| panic!("{words}"));
    assert!(why.starts_with("what hangs on PDU B may be too much for it, as "), "{why}");
    assert!(!why.contains("Whether"), "{why}");
    document.services.insert(Service::new("Lost"));
    let (services, cut, words) = said(&document);
    let first =
        format!("Whether {services} services go on is not known: 2 things about that are not written down. ");
    let rest = words.strip_prefix(&first).unwrap_or_else(|| panic!("{words}"));
    assert!(
        rest.starts_with(&format!("Whether {cut} devices are cut off is not known: what hangs on")),
        "{rest}"
    );
}

/// A transfer switch that says nothing of its inputs is in the strips of its rack, and not in the wall.
#[test]
fn a_transfer_switch_without_inlets_hangs_on_the_strips() {
    use PowerFeed::{A, B};
    let gear = [
        ("a", true, A, Lifecycle::Active),
        ("b", true, B, Lifecycle::Active),
        ("ats", true, A, Lifecycle::Active),
    ];
    let mut document = in_a_rack(&gear);
    document.devices.update("ats", |d| d.look = Some("transfer".into()));
    let stops = |names: &[&str]| {
        let design = Design::new(&document);
        let keys: Vec<Key> = names.iter().map(|n| Key::Device((*n).into())).collect();
        let ask = Ask::new(&design, &keys).unwrap();
        ask.end(design.at(&Key::Device("ats".into())).unwrap()).is_finite()
    };
    assert!(!stops(&["a"]) && !stops(&["b"]) && stops(&["a", "b"]));
}

/// Where what is named would not be enough, the others that are missing are named as well, and nothing
/// that it does not take.
#[test]
fn all_that_is_missing_for_power_is_named() {
    use Lifecycle::{Active, Planned};
    use PowerFeed::{A, B};
    let mut document = in_a_rack(&[
        ("a", true, A, Active),
        ("b", true, B, Planned),
        ("more", true, B, Planned),
        ("spare", true, A, Planned),
        ("one", false, B, Active),
        ("two", false, B, Active),
    ]);
    let few = |document: &mut Document, name: &str, n: usize| {
        document.devices.update(name, |d| d.interfaces.truncate(n));
    };
    few(&mut document, "b", 1);
    few(&mut document, "more", 1);
    let said = |document: &Document| Design::new(document).without_power().unwrap();
    // Two has the first outlet that there is, and one waits for the other.
    let both = "one has no power, because b and more are only planned. \
                two has no power, because more is only planned.";
    assert_eq!(said(&document), both);
    // With that in use two has it, and one waits for the other strip.
    let mut built = document.clone();
    built.devices.update("b", |d| d.status = Some(Active));
    assert_eq!(said(&built), "one has no power, because more is only planned.");
    // One of them is enough for both.
    few(&mut document, "more", 0);
    document.devices.update("b", |d| {
        d.interfaces = (0..8).map(|n| Interface::new(format!("Outlet {n}"))).collect();
    });
    assert_eq!(said(&document), "one and two have no power, because b is only planned.");
}

/// A service without a place leaves it open what any device takes with it, and so does a link that is
/// not cabled. The line over the foot is no all-clear then, on paper and on the page for a phone.
#[test]
fn no_single_device_is_only_said_as_far_as_is_known() {
    let gear =
        [("one", false, PowerFeed::A, Lifecycle::Active), ("two", false, PowerFeed::A, Lifecycle::Active)];
    let mut document = in_a_rack(&gear);
    let words = |document: &Document| {
        let tolls = nexmap_export::onesheet::Tolls::new(&Facts::read(document));
        tolls.alone_words().unwrap()
    };
    assert_eq!(words(&document), "No single device takes anything else with it.");
    document.services.insert(Service::new("Lost"));
    assert_eq!(words(&document), "As far as is known, no single device takes anything else with it.");
}

/// Strip B may give out once all hangs on it. Without strip A that is all there is to say, and it has
/// an entry at the foot even where the two are no feeds.
#[test]
fn a_strip_of_which_only_something_is_not_known_has_an_entry() {
    let gear = [
        ("Strip A", true, PowerFeed::A, Lifecycle::Active),
        ("Strip B", true, PowerFeed::A, Lifecycle::Active),
    ];
    let mut document = in_a_rack(&gear);
    document.devices.update("Strip B", |d| (d.rated_amps, d.rated_volts) = (Some(1.), Some(120.)));
    for name in ["Strip A", "Strip B"] {
        document.devices.update(name, |d| (d.rack_id, d.ru) = (None, None));
    }
    let layer = document.layers.at(0).unwrap().id.clone();
    for name in ["NAS", "Host"] {
        let mut own = Device::new(DeviceType::Server, 0., 0., layer.clone());
        (own.id, own.name) = (name.into(), name.into());
        document.devices.insert(own);
        for strip in ["Strip A", "Strip B"] {
            document.plugs.insert(Plug::new(name.into(), Some(strip.into())));
        }
    }
    let tolls = nexmap_export::onesheet::Tolls::new(&Facts::read(&document));
    let own = tolls.wide.iter().find(|w| w.name == "Strip A").expect("an entry");
    assert_eq!((own.count_words().as_str(), own.open), ("not known", 2));
    let why = "what hangs on Strip B may be too much for it, as NAS and Host have no watts written down.";
    assert_eq!(own.words, format!("Whether NAS and Host go on is not known: {why}"));
    assert!(tolls.alone_words().unwrap().starts_with("As far as is known, "));
}

/// The Sheet has gear where it stands on a floor plan, as the Plan does.
#[test]
fn the_sheet_goes_by_the_floor_plan() {
    let gear =
        [("one", false, PowerFeed::A, Lifecycle::Active), ("two", false, PowerFeed::A, Lifecycle::Active)];
    let mut document = in_a_rack(&gear);
    let set = Location::new("Attic", LocationKind::Room);
    let floor = Location::new("Cellar", LocationKind::Floor);
    for name in ["one", "two"] {
        document.devices.update(name, |d| (d.rack_id, d.location_id) = (None, Some(set.id.clone())));
    }
    let plan = FloorPlan::new(Some(floor.id.clone()), 90., 50.);
    let at = Point { x: 9., y: 9. };
    document.spots.insert(Spot::new(plan.id.clone(), SpotThing::device("two".into()), at));
    document.locations.insert(set);
    document.locations.insert(floor);
    document.floor_plans.insert(plan);
    let facts = Facts::read(&document);
    let place = |name: &str| {
        let own = facts.gear.iter().find(|g| g.name == name).unwrap();
        facts.places[own.place].clone()
    };
    assert_eq!((place("one").as_str(), place("two").as_str()), ("Attic", "Cellar"));
    let paper = onesheet::svg(&document, &SheetOptions::default());
    assert!(String::from_utf8(paper.bytes).unwrap().contains("Cellar"));
}

/// What is out of use is not counted either, and the Sheet says so beside the numbers.
#[test]
fn the_sheet_says_that_what_is_out_of_use_is_not_counted() {
    use Lifecycle::{Active, Decommissioned, Planned};
    use PowerFeed::{A, B};
    let gear = |b: Lifecycle| {
        in_a_rack(&[
            ("a", true, A, Active),
            ("b", true, B, b),
            ("s", false, A, Active),
            ("n", false, A, Planned),
        ])
    };
    let words = |document: &Document| stops::weigh(&Facts::read(document)).planned.unwrap();
    assert_eq!(words(&gear(Active)), "One planned device is not counted.");
    let document = gear(Decommissioned);
    let both = "One planned device is not counted. One device out of use is not counted.";
    assert_eq!(words(&document), both);
    let paper = onesheet::svg(&document, &SheetOptions::default());
    let paper = String::from_utf8(paper.bytes).unwrap();
    assert!(paper.contains("out of use is not counted"));
}

/// What is only planned and finds no outlet has not lost any power, and is not said to have none.
#[test]
fn what_is_planned_is_not_without_power() {
    use PowerFeed::{A, B};
    for (status, has) in [(Lifecycle::Active, true), (Lifecycle::Planned, false)] {
        let document = in_a_rack(&[
            ("a", true, A, Lifecycle::Active),
            ("old", false, A, Lifecycle::Active),
            ("new", false, B, status),
        ]);
        let facts = Facts::read(&document);
        assert_eq!(stops::weigh(&facts).off.is_some(), has);
        assert_eq!(facts.gear.iter().any(|g| g.role.contains("no power")), has);
        let net = Net::new(&document);
        assert_eq!(words(&net, &Tale::calm(&net), 0.).what != "Everything works.", has);
        // Neither does a question draw it as off before.
        let stops = Stops::new(&facts, &[Key::Device("old".into())]).unwrap();
        let new = facts.design.at(&Key::Device("new".into())).unwrap();
        assert_eq!(stops.state(new) == State::Before, has);
    }
}

/// Numbers that are the same every time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }
}

/// How the cords are written down.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cords {
    Nothing,
    Plugs,
    Cables,
}

/// Up to two strips or UPS units on each feed, with gear on them in the rack and beside it.
fn some_rack(dice: &mut Dice, cords: Cords, mixed: bool) -> Document {
    let status = |dice: &mut Dice| match dice.roll(6) {
        0 | 1 if mixed => Lifecycle::Planned,
        2 if mixed => Lifecycle::Decommissioned,
        _ => Lifecycle::Active,
    };
    let mut names: Vec<(String, bool, PowerFeed, Lifecycle)> = Vec::new();
    for feed in [PowerFeed::A, PowerFeed::B] {
        for n in 0..dice.roll(3) {
            names.push((format!("strip {feed:?} {n}"), true, feed.clone(), status(dice)));
        }
    }
    let sources = names.len();
    for n in 0..1 + dice.roll(5) {
        let feed = [PowerFeed::A, PowerFeed::B, PowerFeed::Both][dice.roll(3) as usize].clone();
        names.push((format!("gear {n}"), false, feed, status(dice)));
    }
    let gear: Vec<_> = names.iter().map(|(n, s, f, l)| (n.as_str(), *s, f.clone(), l.clone())).collect();
    let mut document = in_a_rack(&gear);
    for (n, (name, ..)) in names.iter().enumerate() {
        let rated = [None, Some(60.), Some(120.), Some(1000.)][dice.roll(4) as usize];
        let (is_battery, is_outside) = (dice.roll(3) == 0, dice.roll(5) == 0);
        let is_unsaid = dice.roll(6) == 0;
        document.devices.update(name.as_str(), |d| {
            if n >= sources {
                d.rack_id = d.rack_id.take().filter(|_| !is_outside);
                d.watts = d.watts.filter(|_| !is_unsaid);
            } else if is_battery {
                (d.look, d.rated_watts) = (Some("rack".into()), rated);
            } else {
                (d.rated_amps, d.rated_volts) = (rated.map(|w| w / 10.), rated.map(|_| 10.));
            }
        });
        if cords == Cords::Nothing || sources == 0 {
            continue;
        }
        let most = if n < sources { dice.roll(2) } else { dice.roll(3) };
        for cord in 0..most {
            let into = dice.roll(sources as u64) as usize;
            if n < sources && into >= n {
                continue;
            }
            let (own, strip) = (Id::from(name.as_str()), Id::from(names[into].0.as_str()));
            if cords == Cords::Plugs {
                document.plugs.insert(Plug::new(own, Some(strip)));
                continue;
            }
            let mut port = |id: &Id, name: String, kind: &str, part: Option<Id>| {
                let kind = Some(kind.into());
                let port = Interface { kind, part_id: part, ..Interface::new(name) };
                let end = PortRef { device_id: id.clone(), iface_id: port.id.clone() };
                document.devices.update(id.as_str(), |d| d.interfaces.push(port.clone()));
                end
            };
            let part = DevicePart::new(PartKind::Supply);
            let from = port(&own, format!("PSU {cord}"), "C14 inlet", Some(part.id.clone()));
            let to = port(&strip, format!("Outlet {name} {cord}"), "C13 outlet", None);
            document.devices.update(own.as_str(), |d| d.parts.push(part.clone()));
            document.rack_cables.insert(RackCable::new(from, to, "#000000"));
        }
    }
    document
}

/// For each feed the Sheet says what the Plan says when all that is on that feed in the wall fails:
/// whatever the cords, and whatever is in use, planned or out of use.
#[test]
fn the_sheet_says_of_every_feed_what_the_plan_says() {
    let mut dice = Dice(0x2545_f491_4f6c_dd1d);
    let (mut calm, mut lost, mut open) = (0, 0, 0);
    for round in 0..3000 {
        let cords = [Cords::Nothing, Cords::Plugs, Cords::Cables][round % 3];
        let document = some_rack(&mut dice, cords, round % 4 > 0);
        let (facts, design) = (Facts::read(&document), Design::new(&document));
        for (feed, own) in [("Feed A", PowerFeed::A), ("Feed B", PowerFeed::B)] {
            let net = &design.net;
            let is_other = |from: usize| {
                let device = net.nodes[from].device.as_ref().and_then(|id| document.devices.get(id.as_str()));
                device.is_some_and(|d| d.power_feed != Some(own.clone()))
                    && net.status[from] == net::Status::InUse
            };
            let is_source = |d: &&Device| {
                let node = net.of(&d.id).unwrap();
                d.device_type == DeviceType::Ups
                    && d.power_feed == Some(own.clone())
                    && net.status[node] == net::Status::InUse
                    && !design.is_off(design.thing_of(node).unwrap())
                    && !net.leads.iter().any(|l| l.power && l.to == node && is_other(l.from))
            };
            let sources: Vec<Key> =
                document.devices.iter().filter(is_source).map(|d| Key::Device(d.id.clone())).collect();
            let told = facts.feeds.iter().find(|f| f.name == feed);
            assert_eq!(told.is_none(), sources.is_empty(), "{feed} {cords:?}");
            let Some(told) = told else { continue };
            let ask = Ask::new(&design, &sources).unwrap();
            let stops: Vec<&str> = document
                .devices
                .iter()
                .filter(|d| d.device_type != DeviceType::Ups)
                .filter(|d| {
                    let thing = design.at(&Key::Device(d.id.clone())).unwrap();
                    !design.is_planned(thing) && !design.is_off(thing) && ask.end(thing).is_finite()
                })
                .map(|d| d.name.as_str())
                .collect();
            if told.fine.contains("Everything has the other feed") {
                calm += 1;
                assert!(stops.is_empty(), "{feed} {cords:?}: {} but {stops:?} stop", told.fine);
            }
            lost += usize::from(!stops.is_empty());
            // The all-clear is only where the Plan leaves nothing open, and else both are said.
            let is_open = !ask.open(&design).0.is_empty();
            open += usize::from(is_open);
            assert_eq!(told.fine.contains("not known"), is_open, "{feed} {cords:?}: {}", told.fine);
            assert_eq!(told.bad.contains("not known"), is_open, "{feed} {cords:?}: {}", told.bad);
            assert_eq!(told.dark, stops.len(), "{feed} {cords:?}: {} but {stops:?} stop", told.fine);
        }
    }
    assert!(calm > 100 && lost > 100 && open > 40, "{calm} {lost} {open}");
}

/// Two strips, of which B carries 120 W, and gear on both that nobody has written the watts of: the
/// foot of the Sheet says that it is not known, whole, and no line there says that nothing stops.
#[test]
fn the_foot_says_what_is_not_known_and_why() {
    let gear = [
        ("Strip A", true, PowerFeed::A, Lifecycle::Active),
        ("Strip B", true, PowerFeed::B, Lifecycle::Active),
        ("NAS", false, PowerFeed::Both, Lifecycle::Active),
    ];
    let mut document = in_a_rack(&gear);
    document.devices.update("Strip B", |d| (d.rated_amps, d.rated_volts) = (Some(1.), Some(120.)));
    let feed = |document: &Document| {
        let facts = Facts::read(document);
        let tolls = nexmap_export::onesheet::Tolls::new(&facts);
        let own = tolls.wide.iter().find(|w| w.name == "Feed A").unwrap().clone();
        (own.count_words(), own.words, tolls.alone_words().unwrap())
    };
    document.devices.update("NAS", |d| d.watts = Some(50.));
    let known = feed(&document);
    assert_eq!(known.1, "Nothing stops. Everything has the other feed.");
    assert_eq!((known.0.as_str(), known.2.starts_with("No single device")), ("0 stop", true));
    document.devices.update("NAS", |d| d.watts = None);
    let open = feed(&document);
    let why = "what hangs on Strip B may be too much for it, as NAS has no watts written down.";
    assert_eq!(open.1, format!("Whether NAS goes on is not known: {why}"));
    assert_eq!(open.0, "not known");
    assert!(open.2.starts_with("As far as is known, no single device"), "{}", open.2);
}
