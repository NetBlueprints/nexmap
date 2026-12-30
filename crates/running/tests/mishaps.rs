//! What stops in the two sample designs, and in which order.

use nexmap_model::{Document, Need, Person, PersonKind, Target};
use nexmap_running::{
    net::{Kind, Net, Upset},
    samples,
    tale::{ARRIVES, FADE, MINUTE, Mishap, Tale, advice, words},
};

fn home() -> Document {
    samples::home()
}

fn office() -> Document {
    samples::office()
}

fn net(document: &Document) -> Net {
    Net::new(document)
}

fn cat(net: &Net) -> Mishap {
    Mishap::Cat(net.named("Power strip").expect("no strip"))
}

/// Names of what is down at the end, without what was broken.
fn down(net: &Net, tale: &Tale) -> Vec<String> {
    let mut names: Vec<String> = tale.stopped(net, 1e3).into_iter().map(|(_, n)| n.name.clone()).collect();
    names.sort();
    names
}

fn after(net: &Net, mishap: Mishap) -> Tale {
    Tale::happen(net, mishap, 0., &Tale::calm(net))
}

fn lead(net: &Net, from: &str, to: &str, power: bool) -> usize {
    let (a, b) = (net.named(from).expect("no such device"), net.named(to).expect("no such device"));
    let is = |l: &nexmap_running::net::Lead| {
        l.power == power && ((l.from, l.to) == (a, b) || (l.from, l.to) == (b, a))
    };
    net.leads.iter().position(is).expect("no such lead")
}

#[test]
fn all_is_well_before_anything_happens() {
    for sample in [home(), office()] {
        let net = net(&sample);
        assert!(net.solve(&Upset::default()).up.iter().all(|up| *up));
        assert!(net.nodes.iter().all(|n| !n.name.starts_with("blank") && !n.name.starts_with("cm-")));
    }
}

#[test]
fn the_cat_takes_the_server_and_everything_on_it() {
    let net = net(&home());
    let tale = after(&net, cat(&net));
    // The network stands, but without names Kit finds nobody.
    let expected = [
        "Ada",
        "Backups",
        "DNS",
        "Films",
        "Home server",
        "Kit",
        "Lights",
        "Otto",
        "Photos",
        "Sam",
        "Study PC",
    ];
    assert_eq!(down(&net, &tale), expected);
    let step = |name: &str| tale.state.step[net.named(name).unwrap()];
    assert!(step("Power strip") < step("Home server"));
    assert!(step("Home server") < step("Films"));
    assert!(step("DNS") < step("Kit"));
}

#[test]
fn a_digger_only_ends_what_goes_outside() {
    let net = net(&home());
    assert_eq!(down(&net, &after(&net, Mishap::Digger)), ["Kit"]);
    // The same as the cable between the router and the box on the wall.
    let pulled = Mishap::Pulled(lead(&net, "Router", "Fibre box", false));
    assert_eq!(down(&net, &after(&net, pulled)), ["Kit"]);
}

#[test]
fn the_ups_holds_the_network_until_its_battery_is_empty() {
    let net = net(&home());
    let tale = after(&net, Mishap::Outage);
    let ups = net.named("UPS").unwrap();
    let up = |tale: &Tale, name: &str| tale.state.up[net.named(name).unwrap()];
    for name in ["UPS", "Router", "Switch", "NAS", "Fibre box", "Wi-Fi", "Laptop"] {
        assert!(up(&tale, name), "{name}");
    }
    for name in ["TV", "Home server", "Study PC"] {
        assert!(!up(&tale, name), "{name}");
    }
    // 84 Wh over a router, a switch, a NAS, the fibre box and an access point: 115 W.
    let minutes = net.minutes_of(ups, net.load(ups, &tale.upset)).unwrap().minutes().unwrap();
    assert!((minutes - 84. / 115. * 60.).abs() < 0.01, "{minutes}");
    assert!(tale.runs_out(&net, 5.).is_none());
    let empty = tale.runs_out(&net, 1. + minutes * MINUTE).unwrap();
    for name in ["UPS", "Router", "NAS", "Wi-Fi"] {
        assert!(!up(&empty, name), "{name}");
    }
    assert!(empty.runs_out(&net, 1e4).is_none());
}

#[test]
fn a_plug_out_of_the_wall_costs_nobody_anything_at_first() {
    let net = net(&home());
    let tale = after(&net, Mishap::Pulled(lead(&net, "The mains", "UPS", true)));
    assert_eq!(down(&net, &tale), Vec::<String>::new());
    assert_eq!(tale.batteries.len(), 1);
}

#[test]
fn everything_wakes_after_what_it_hangs_on() {
    let net = net(&home());
    let tale = after(&net, Mishap::Outage).mend(&net, 20.);
    let at = |name: &str| tale.turn(net.named(name).unwrap()).map(|t| t.0).unwrap();
    assert!(at("The mains") < at("Power strip"));
    assert!(at("Power strip") < at("Home server"));
    assert!(at("Home server") < at("Films"));
    assert!(at("Films") < at("Sam"));
    let end = tale.end();
    assert!((0..net.nodes.len()).all(|i| tale.level(i, end + FADE) == 1.));
}

#[test]
fn the_office_goes_on_when_the_cleaner_needs_a_socket() {
    let net = net(&office());
    assert_eq!(
        down(&net, &after(&net, Mishap::Cleaner(net.named("Floor strip").unwrap()))),
        ["Accounts", "Desk 1"]
    );
    // The laptop has a battery of its own, but not without its Wi-Fi.
    let pulled = Mishap::Pulled(lead(&net, "Switch 2", "Wi-Fi", false));
    assert_eq!(down(&net, &after(&net, pulled)), ["Sales"]);
}

#[test]
fn it_is_said_in_plain_words() {
    let net = net(&home());
    let tale = after(&net, cat(&net));
    let said = words(&net, &tale, 60.);
    assert_eq!(said.what, "The cat has chosen the power strip.");
    assert_eq!(said.then, "The home server and the study PC go dark, and five services with them.");
    // Nothing has stopped yet when the cat is still on its way.
    assert_eq!(words(&net, &tale, ARRIVES * 0.5).then, "Nothing has stopped yet.");
    let woken = words(&net, &tale.mend(&net, 60.), 0.);
    assert_eq!(woken.then, "First the home server and the study PC, and then the five services.");
}

#[test]
fn advice_is_only_given_when_it_would_help() {
    let net = net(&home());
    let advice_for = |mishap| advice(&net, &after(&net, mishap));
    let told = advice_for(cat(&net)).unwrap();
    assert!(told.text.starts_with("The home server is not on the UPS."), "{}", told.text);
    let moved = net.moved(told.device, told.to);
    assert_eq!(down(&moved, &after(&moved, cat(&moved))), ["Ada", "Study PC"]);
    assert_eq!(advice_for(Mishap::Digger), None);
}

#[test]
fn a_design_with_nothing_in_it_is_no_trouble() {
    let net = Net::new(&Document::new("Empty"));
    for mishap in [Mishap::Cat(99), Mishap::Digger, Mishap::Outage, Mishap::Pulled(99)] {
        let tale = after(&net, mishap);
        assert!(net.nodes.iter().all(|n| n.kind == Kind::Mains));
        let _ = (words(&net, &tale, 1.), advice(&net, &tale), tale.mend(&net, 1.));
    }
}

#[test]
fn coffee_stops_one_machine_and_whoever_sits_there() {
    let net = net(&home());
    let node = net.named("Study PC").expect("no such device");
    let tale = after(&net, Mishap::Coffee(node));
    assert_eq!(down(&net, &tale), ["Ada"]);
    assert!(words(&net, &tale, 1e3).what.contains("study PC"));
}

#[test]
fn people_say_what_they_do_and_what_they_miss() {
    let mut document = home();
    let photos = document.services.iter().find(|s| s.name == "Photos").unwrap().id.clone();
    document.people.insert(Person {
        size: Some(4),
        needs: vec![Need::new([Target::service(photos)])],
        ..Person::new("The club", PersonKind::Team)
    });
    let net = net(&document);
    let who = |name: &str| net.people.iter().find(|p| p.name == name).unwrap();
    assert_eq!(who("Ada").content, " is sorting photos");
    assert_eq!(who("The club").content, ": sorting photos");
    let tale = after(&net, cat(&net));
    let missed = tale.state.because[who("The club").node];
    assert_eq!(net.lost(&document, missed), " cannot get at the photos");
    assert_eq!(net.lost(&document, None), " cannot go on");
}

#[test]
fn lightning_takes_the_power_and_the_line_and_leaves_the_ups() {
    let net = net(&home());
    let tale = after(&net, Mishap::Storm);
    let down = down(&net, &tale);
    assert!(down.iter().any(|n| n == "Home server") && down.iter().any(|n| n == "Kit"));
    assert!(!tale.batteries.is_empty() && !down.iter().any(|n| n == "NAS"));
}

/// What wakes up again is as much as went dark, and what it began with is told apart.
#[test]
fn as_many_wake_up_as_went_dark() {
    let mut document = home();
    let layer = document.layers.at(0).unwrap().id.clone();
    for name in ["Box 1", "Box 2", "Box 3"] {
        let device = nexmap_model::Device::new(nexmap_model::DeviceType::Server, 0., 0., layer.clone());
        document.devices.insert(nexmap_model::Device { name: name.into(), ..device });
    }
    let net = net(&document);
    let tale = after(&net, Mishap::Storm);
    let dark = words(&net, &tale, 60.).then;
    let line = net.nodes.iter().find(|n| n.kind == Kind::Line).unwrap().name.clone();
    let woken = words(&net, &tale.mend(&net, 60.), 1.).then;
    let number = |text: &str| {
        let words: Vec<&str> = text.split_whitespace().collect();
        let at = words.iter().position(|w| w.starts_with("devices")).unwrap_or_else(|| panic!("{text}"));
        words[at - 1].to_lowercase()
    };
    assert_eq!(number(&dark), number(&woken), "{dark} {woken}");
    assert!(woken.starts_with(&format!("First {line}, then ")), "{woken}");
}

/// One of two plugs is out, and the machine says why it goes on.
#[test]
fn a_second_power_supply_is_told_when_a_plug_is_out() {
    let mut document = nexmap_model::Document::new("Room");
    let rack = nexmap_model::Rack::new("Rack 1", 24);
    let (id, layer) = (rack.id.clone(), document.layers.at(0).unwrap().id.clone());
    document.racks.insert(rack);
    let device = |name: &str, kind, ru: i32| nexmap_model::Device {
        rack_id: Some(id.clone()),
        ru: Some(ru),
        ru_span: Some(1),
        name: name.into(),
        ..nexmap_model::Device::new(kind, 0., 0., layer.clone())
    };
    use nexmap_model::{DeviceType::Server, PowerFeed};
    for feed in nexmap_rack::Feed::BOTH {
        let strip = nexmap_rack::suggestions::add_strip(&mut document, &id, feed).unwrap();
        document.devices.update(strip.as_str(), |d| d.name = format!("PDU {feed}"));
    }
    document
        .devices
        .insert(nexmap_model::Device { power_feed: Some(PowerFeed::Both), ..device("srv-01", Server, 4) });
    document
        .devices
        .insert(nexmap_model::Device { power_feed: Some(PowerFeed::A), ..device("srv-02", Server, 5) });
    let net = net(&document);
    let then = |from: &str, to: &str| {
        words(&net, &after(&net, Mishap::Pulled(lead(&net, from, to, true))), 60.).then
    };
    assert_eq!(then("PDU A", "srv-01"), "It has a second power supply, and goes on.");
    // The second one leaves the first where it is: out.
    let plugs = ["PDU A", "PDU B"].map(|from| lead(&net, from, "srv-01", true));
    let one = after(&net, Mishap::Pulled(plugs[0]));
    let both = Tale::happen(&net, Mishap::Pulled(plugs[1]), 60., &one);
    let said = words(&net, &both, 60.);
    assert_eq!(said.what, "Two plugs of srv-01 are out.");
    assert!(said.then.ends_with("-01 goes dark."), "{}", said.then);
    assert_eq!(down(&net, &both), ["srv-01"]);
    let back = both.plug_in(&net, &plugs[1..], 60.).unwrap();
    assert_eq!(words(&net, &back, 60.).then, "It has a second power supply, and goes on.");
    assert!(both.plug_in(&net, &plugs, 60.).is_none(), "then all is as it was");
    assert!(then("PDU A", "srv-02").ends_with("-02 goes dark."));

    // A transfer switch has one plug on each strip, and what is in it goes on with either.
    let made = nexmap_rack::catalogue::gear("transfer").unwrap();
    let ats = nexmap_rack::placement::mount_new(&mut document, made, id.as_str(), &made.slot(8, 1)).unwrap();
    document.devices.update(ats.as_str(), |d| d.name = "ATS".into());
    let net = self::net(&document);
    let pull = |from: &str, to: &str| {
        words(&net, &after(&net, Mishap::Pulled(lead(&net, from, to, true))), 60.).then
    };
    assert_eq!(pull("PDU A", "ATS"), "It goes on from its other input.");
    assert_eq!(pull("PDU B", "ATS"), "It goes on from its other input.");
    assert!(pull("ATS", "srv-02").ends_with("-02 goes dark."));
}

/// What somebody has called their own takes no article, and a word for a thing does.
#[test]
fn a_name_that_somebody_gave_has_no_article() {
    let mut home = Document::new("Home");
    drop(nexmap_running::typed::enter(
        &mut home,
        "Internet\nRouter\n Wi-Fi: access point\n  my phone\n  jonas phone\n  kitchen tablet\n  Vault: server",
    ));
    let net = net(&home);
    let pulled = Mishap::Pulled(lead(&net, "Router", "Wi-Fi", false));
    let tale = after(&net, pulled).and_cut(&net, &nexmap_running::cut::Ways::new(&home, &net));
    let then = words(&net, &tale, 60.).then;
    assert_eq!(then, "Five devices are without internet: the Wi-Fi, my phone, jonas phone and two more.");
}

/// A shop where nobody has written down who works there.
#[test]
fn the_things_say_who_would_notice_when_nobody_is_written_down() {
    let mut shop = Document::new("Corner shop");
    drop(nexmap_running::typed::enter(
        &mut shop,
        "Internet\nRouter from the phone company\n Till\n Office computer\n Back room computer\n Camera\n Wi-Fi\n   my phone",
    ));
    let net = net(&shop);
    let tale = after(&net, Mishap::Digger);
    let said = words(&net, &tale, 60.);
    assert_eq!(said.then, "The till, two computers, the phone and the camera are offline.");
    // It is a shop, and nobody lives in it.
    let design = nexmap_running::plan::Design::new(&shop);
    let blocks = nexmap_running::layout::blocks(&design);
    let rooms: Vec<String> = blocks.iter().flat_map(|b| b.rooms()).map(str::to_owned).collect();
    assert!(rooms.contains(&"Shop".to_owned()) && !rooms.iter().any(|r| r.contains("Living")), "{rooms:?}");
}

#[test]
fn a_card_terminal_is_no_till() {
    let mut document = home();
    let id = document.devices.iter().find(|d| d.name == "Study PC").unwrap().id.clone();
    let sort = |document: &Document| {
        let net = net(document);
        net.nodes[net.named("Study PC").unwrap()].sort.clone().unwrap()
    };
    document.devices.update(id.as_str(), |d| d.device_type = nexmap_model::DeviceType::PointOfSale);
    assert_eq!(sort(&document), nexmap_model::DeviceType::PointOfSale);
    document.devices.update(id.as_str(), |d| d.look = Some("card".into()));
    assert_eq!(sort(&document), nexmap_running::net::card_terminal());
}
