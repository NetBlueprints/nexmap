//! Other ways to the internet beside a line that is drawn: a modem or an ONT is gear like any other,
//! and a satellite terminal or a cellular router has a way of its own, unless a line comes through it.

use DeviceType::*;
use nexmap_export::onesheet::{read::Facts, stops::Stops};
use nexmap_plan::blast::{StressTest, Target};
use nexmap_running::{
    net::Net,
    tale::{Mishap, Tale, words},
};

use super::*;

/// What only passes a line on.
fn hands_on(kind: &DeviceType) -> bool {
    matches!(
        kind,
        Modem
            | Ont
            | MediaConverter
            | PoeInjector
            | SatelliteTerminal
            | BaseStation
            | MicrowaveLink
            | Olt
            | Dslam
            | OpticalMux
            | NetworkTap
    )
}

/// Whether a line is reached from a device over what is drawn, passing only through some kinds.
fn reaches_a_line(p: &Plan, from: usize, passes: &dyn Fn(&DeviceType) -> bool) -> bool {
    let mut seen = vec![false; p.devs.len()];
    let mut next = vec![from];
    while let Some(at) = next.pop() {
        if is_line(p, at) {
            return true;
        }
        if std::mem::replace(&mut seen[at], true) || at != from && !passes(&p.devs[at].kind) {
            continue;
        }
        next.extend(p.links.iter().filter(|l| l.0 == at).map(|l| l.1));
        next.extend(p.links.iter().filter(|l| l.1 == at).map(|l| l.0));
    }
    false
}

pub fn is_beside_a_line(p: &Plan, d: usize) -> bool {
    reaches_a_line(p, d, &|_| true)
}

/// Whether it has a way to the internet of its own, beside a line that is drawn in its network.
pub fn has_own_way(p: &Plan, d: usize) -> bool {
    matches!(p.devs[d].kind, SatelliteTerminal | CellularRouter)
        && is_beside_a_line(p, d)
        && !reaches_a_line(p, d, &hands_on)
}

fn plan(devs: &[DeviceType], links: &[(usize, usize)]) -> Plan {
    Plan {
        devs: devs.iter().cloned().map(own).collect(),
        links: links.iter().map(|l| link(l.0, l.1)).collect(),
        ..Plan::default()
    }
}

/// How many are lost when one device fails: by the stress test, which has to agree with Health where
/// that lists it, and by Lifelines with its sentence.
fn lost(doc: &Document, d: usize) -> (usize, usize, String) {
    let gone = id('d', d);
    let stress = StressTest::new(doc).fail([&gone], &Target::AnyExit).isolated.len();
    let points = nexmap_engine::health::single_points(doc);
    if let Some(health) = points.iter().find(|s| s.device == gone) {
        assert_eq!(health.isolates, stress, "Health and the stress test, d{d}");
    }
    let design = Design::new(doc);
    let ask = Ask::new(&design, &[Key::Device(gone)]).unwrap();
    (stress, ask.carries(&design).lost, planned::all_said(&design, &ask))
}

fn holds(devs: &[DeviceType], links: &[(usize, usize)], right: &[usize]) {
    let doc = document(&plan(devs, links));
    for (d, right) in right.iter().enumerate() {
        let (stress, plan, said) = lost(&doc, d);
        assert_eq!((stress, plan), (*right, *right), "{devs:?}, d{d} fails: {said}");
    }
}

/// A line that comes in through one box after another. All of it hangs on the line, and what is
/// behind each box on that box.
#[test]
#[ignore = "waits for the rule about a second way out"]
fn a_line_through_several_boxes_is_one_line() {
    holds(&[Isp, Modem, Router, Laptop], &[(0, 1), (1, 2), (2, 3)], &[3, 2, 1]);
    for first in [
        Ont,
        MediaConverter,
        BaseStation,
        MicrowaveLink,
        Olt,
        Dslam,
        OpticalMux,
        NetworkTap,
        SatelliteTerminal,
    ] {
        for second in [Modem, Ont, CellularRouter, SatelliteTerminal] {
            let devs = [Isp, first.clone(), second, Router, Laptop];
            holds(&devs, &[(0, 1), (1, 2), (2, 3), (3, 4)], &[4, 3, 2, 1]);
        }
    }
    // Two on one line, and two sites that a pair of modems joins.
    holds(&[Isp, Modem, Modem, Router, Laptop], &[(0, 1), (0, 2), (1, 3), (2, 3), (3, 4)], &[4, 0, 0, 1]);
    let pair = [Isp, Router, Modem, Modem, Router, Laptop];
    holds(&pair, &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 5)], &[5, 4, 3, 2, 1]);
    // A cloud is the line where no provider is drawn.
    holds(&[Cloud, Modem, Router, Laptop], &[(0, 1), (1, 2), (2, 3)], &[3, 2, 1]);
}

/// A modem or an ONT beside the line may have no line of its own: that would have to be drawn.
#[test]
#[ignore = "waits for the rule about a second way out"]
fn a_modem_beside_a_line_is_no_second_one() {
    for kind in [Modem, Ont] {
        holds(&[Isp, Router, kind.clone(), Laptop], &[(0, 1), (1, 2), (1, 3)], &[3, 2, 0]);
        holds(&[Isp, Router, kind, Laptop, Isp], &[(0, 1), (1, 2), (1, 3), (4, 2)], &[0, 1, 0, 0, 0]);
    }
}

/// A satellite terminal or a cellular router beside the line is one, and it is said that its line is
/// not drawn. Only while it runs: not without power, and not when it is planned or out of use.
#[test]
#[ignore = "waits for the rule about a second way out"]
fn a_dish_beside_a_line_is_a_second_way_out() {
    for kind in [SatelliteTerminal, CellularRouter] {
        let p = plan(&[Isp, Router, kind.clone(), Switch, Laptop], &[(0, 1), (1, 2), (1, 3), (3, 4)]);
        let doc = document(&p);
        for (d, right) in [0, 2, 0, 1].into_iter().enumerate() {
            let (stress, plan, said) = lost(&doc, d);
            assert_eq!((stress, plan), (right, right), "{kind}, d{d} fails: {said}");
        }
        let said = lost(&doc, 0).2;
        assert!(said.contains("The line behind d2 is not drawn"), "{kind}: {said}");
        let without = |p: &Plan, broken: &[usize]| {
            let design = Design::new(&document(p));
            let b = Broken { dev: broken.to_vec(), ..Broken::default() };
            let ask = Ask::new(&design, &keys(&b)).unwrap();
            assert_eq!(ask.offline.len() + ask.cut.len(), 3, "{kind}: {}", ask.sentence(&design));
        };
        without(&p, &[0, 2]);
        // Its power strip fails, and with it the terminal.
        let mut dark = p.clone();
        dark.devs.push(Dev { strip: true, ..own(Ups) });
        dark.plugs = vec![(2, Some(5))];
        without(&dark, &[0, 5]);
        for status in [Status::Planned, Status::Out] {
            let mut p = p.clone();
            p.devs[2].status = status;
            without(&p, &[0]);
        }
    }
}

/// A link without a cable in the racks still says that the line comes through the box.
#[test]
fn a_gap_in_the_racks_makes_no_second_line() {
    let mut p = plan(&[Isp, Ont, CellularRouter, Switch, Laptop], &[(0, 1), (1, 2), (2, 3), (3, 4)]);
    (p.links[0].3, p.links[2].3) = (How::Both, How::Both);
    let own = truth(&p, &Broken { dev: vec![0], ..Broken::default() });
    assert!(own.offline.iter().skip(1).all(|o| *o != Some(false)) && !has_own_way(&p, 2));
    let (_, _, said) = lost(&document(&p), 0);
    assert!(!said.contains("is not drawn"), "{said}");
}

/// What is said when one device fails, each by the place where it stands: a digger is a line that fails.
fn in_every_view(doc: &Document, d: usize) -> Vec<(&'static str, String)> {
    let (_, _, plan) = lost(doc, d);
    let stress = StressTest::new(doc).fail([&id('d', d)], &Target::AnyExit).verdict(doc).sentence;
    let facts = Facts::read(doc);
    let sheet = Stops::new(&facts, &[Key::Device(id('d', d))]).unwrap().words(&facts);
    let net = Net::new(doc);
    let rooms = words(&net, &Tale::happen(&net, Mishap::Digger, 0., &Tale::calm(&net)), 1.);
    vec![
        ("the Plan", plan),
        ("the stress test", stress),
        ("the Sheet", format!("{} {}", sheet.0, sheet.1)),
        ("Rooms", format!("{} {}", rooms.what, rooms.then)),
    ]
}

/// A service on the last device, so that the documentation has its list of what stops the most.
fn with_a_service(mut p: Plan) -> Plan {
    let last = p.devs.len() - 1;
    p.devs[last].kind = Server;
    p.svcs.push(Svc {
        hosts: vec![To::Dev(last)],
        needs: vec![],
        data: vec![],
        through: None,
        guesses: vec![],
        status: Status::Used,
    });
    p
}

/// A line that is only taken for granted is named beside every answer that rests on it, and in every
/// file with a list that shows only the numbers. Nowhere if the line comes through the box.
#[test]
#[ignore = "waits for the rule about a second way out"]
fn a_line_that_is_not_drawn_is_named_everywhere() {
    for kind in [SatelliteTerminal, CellularRouter] {
        let beside = [(0, 1), (1, 2), (1, 3), (3, 4)];
        let through = [(0, 2), (2, 1), (1, 3), (3, 4)];
        for (links, is_beside) in [(beside, true), (through, false)] {
            let p = with_a_service(plan(&[Isp, Router, kind.clone(), Switch, Laptop], &links));
            let files = times::files(&p).into_iter();
            // The picture and the table of the Plan give no answers.
            let files = files.filter(|(name, _)| !matches!(*name, "the plan" | "the table"));
            for (place, said) in in_every_view(&document(&p), 0).into_iter().chain(files) {
                let has = said.contains("The line behind d2 is not drawn");
                assert_eq!(has, is_beside, "{place}, {kind}: {said}");
            }
        }
    }
}

/// If the internet itself is gone, a line of its own is no help.
#[test]
#[ignore = "waits for the rule about a second way out"]
fn no_second_way_helps_without_the_internet() {
    for kind in [SatelliteTerminal, CellularRouter] {
        let mut p = with_a_service(plan(
            &[Isp, Router, kind.clone(), Switch, Laptop],
            &[(0, 1), (1, 2), (1, 3), (3, 4)],
        ));
        // The internet is only there to be asked about where something needs it.
        p.svcs[0].needs = vec![Want { any: vec![To::Net], least: 1, optional: true }];
        let design = Design::new(&document(&p));
        let count = |key: Key| {
            let ask = Ask::new(&design, &[key]).unwrap();
            (ask.offline.len() + ask.cut.len(), ask.sentence(&design))
        };
        let (gone, said) = count(Key::Internet);
        assert_eq!(gone, 4, "{kind}: {said}");
        let (gone, said) = count(Key::Device(id('d', 0)));
        assert_eq!(gone, 0, "{kind}: {said}");
    }
}

/// Two sites with a VPN between them, and a line at each, or a mobile one or a dish at the second.
fn two_sites() -> [Document; 3] {
    let ways = [(0, 1), (1, 2), (1, 3), (3, 4), (5, 3)];
    let lines = plan(&[Isp, Firewall, Laptop, Firewall, Laptop, Isp], &ways);
    let mobile = plan(&[Isp, Firewall, Laptop, CellularRouter, Laptop], &ways[..4]);
    let dish = plan(&[Isp, Firewall, Laptop, Firewall, Laptop, SatelliteTerminal], &ways);
    [lines, mobile, dish].map(|p| {
        let mut doc = document(&p);
        doc.links.update("l2", |l| l.link_type = Some("VPN".into()));
        doc
    })
}

const OVER_A_VPN: &str = "Sites are joined by a VPN here. NexMap takes it that the VPN still works. \
    A VPN needs the internet line at both ends, so check the site whose line failed.";

/// The line of one site fails. Whoever is counted as reached over the VPN is said to be so, in every
/// view, and without a VPN nothing is said of one.
#[test]
#[ignore = "waits for the sentence about a VPN"]
fn an_answer_that_goes_over_a_vpn_says_so() {
    let [lines, ..] = two_sites();
    let mut cabled = lines.clone();
    cabled.links.update("l2", |l| l.link_type = None);
    let mut silent = Vec::new();
    for d in [0, 5] {
        for (place, said) in in_every_view(&lines, d) {
            if !said.contains(OVER_A_VPN) {
                silent.push(format!("{place}, d{d}: {said}"));
            }
        }
        for (place, said) in in_every_view(&cabled, d) {
            assert!(!said.contains("VPN"), "{place}, d{d}: {said}");
        }
    }
    assert!(silent.is_empty(), "no word of the VPN: {silent:#?}");
}

/// A mobile line or a dish at the other end is no way out over the VPN: the first site is without.
#[test]
#[ignore = "waits for the rule about a second way out"]
fn a_dish_behind_a_vpn_is_no_way_out() {
    let [_, others @ ..] = two_sites();
    for doc in others {
        let (stress, plan, said) = lost(&doc, 0);
        assert!(stress >= 2 && plan >= 2, "{stress} and {plan}: {said}");
    }
}

/// The tunnel goes over the line that failed, so the first site has no internet, whatever the other
/// one has.
#[test]
#[ignore = "for 0.9.0: a link of type VPN counts as a way to the internet of the other site"]
fn a_vpn_is_no_way_to_the_internet_of_the_other_site() {
    for doc in two_sites() {
        let (stress, plan, said) = lost(&doc, 0);
        assert_eq!((stress, plan), (2, 2), "{said}");
    }
}

/// Everything at random, against the calculation.
#[test]
#[ignore = "waits for the rule about a second way out"]
fn at_random() {
    let second = Has { second: true, ..PLAIN };
    in_these([
        ("second ways", second),
        ("second ways, loose ends", Has { sites: true, placed: false, ..second }),
        (
            "second ways, much open",
            Has {
                cables: true,
                status: true,
                unknown_watts: true,
                unknown_battery: true,
                placed: false,
                ..second
            },
        ),
        ("second ways, no line", Has { lineless: true, placed: false, ..second }),
    ]);
}
