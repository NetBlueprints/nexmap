//! What is said beside what is so, by hand: each the smallest design that shows it.

use super::*;
use DeviceType::*;

fn design_of(devs: &[DeviceType], links: &[(usize, usize)], plugs: &[(usize, Option<usize>)]) -> Plan {
    Plan {
        devs: devs.iter().cloned().map(own).collect(),
        links: links.iter().map(|l| link(l.0, l.1)).collect(),
        plugs: plugs.to_vec(),
        ..Plan::default()
    }
}

fn gone(d: usize) -> Broken {
    Broken { dev: vec![d], ..Broken::default() }
}

/// Two networks without a line, one behind a router and one behind a firewall, each with two laptops
/// in a row. In a power cut four laptops are said to reach a router no longer, and two had none.
#[test]
#[ignore = "the way out of the first is taken for all (way in plan/ask.rs)"]
fn nobody_loses_a_router_that_never_had_one() {
    let p = design_of(
        &[Router, Laptop, Laptop, Firewall, Laptop, Laptop],
        &[(0, 1), (1, 2), (3, 4), (4, 5)],
        &[],
    );
    let design = Design::new(&document(&p));
    let ask = Ask::new(&design, &[Key::Mains]).unwrap();
    let said = ask.sentence(&design);
    assert_eq!(ask.strays.len(), 4, "{said}");
    assert!(!said.contains("4 devices no longer reach a router"), "{said}");
}

/// A router, a switch and a server. The switch fails: the server is cut off, and the router is left
/// alone, which is not the same. The sentence and the list beside it both say 1.
#[test]
#[ignore = "a way out that is left alone is cut off in the sentence and not in the list (lost in plan/ask.rs)"]
fn the_sentence_and_the_list_count_the_same() {
    let p = design_of(&[Router, Switch, Server], &[(0, 1), (1, 2)], &[]);
    let design = Design::new(&document(&p));
    let ask = Ask::new(&design, &keys(&gone(1))).unwrap();
    let sentence = ask.sentence(&design);
    assert_eq!((ask.carries(&design).lost, ask.cut.len()), (1, 1), "{sentence}");
    assert_eq!(sentence, "Nothing stops, but one device is cut off.");
}

/// What is at a provider: Health says that losing the firewall cuts off one device, and the Plan
/// that nothing else stops.
#[test]
#[ignore = "Health counts what is at a provider as a device here (is_outside in health.rs)"]
fn health_and_the_plan_agree_about_a_provider() {
    for kind in AT_A_PROVIDER.into_iter().filter(|k| *k != InternetGateway && *k != Cloud) {
        let p = design_of(&[Isp, Firewall, kind.clone()], &[(0, 1), (1, 2)], &[]);
        let doc = document(&p);
        let design = Design::new(&doc);
        let ask = Ask::new(&design, &keys(&gone(1))).unwrap();
        let points = nexmap_engine::health::single_points(&doc);
        let health = points.iter().find(|s| s.device == id('d', 1)).map_or(0, |s| s.isolates);
        assert_eq!(health, ask.carries(&design).lost, "{kind}: {}", ask.sentence(&design));
    }
}

/// One of two routers fails and the other still runs, out of reach: true, and in the right number.
/// The other one is left alone, and is not cut off.
#[test]
fn a_router_out_of_reach_is_no_longer_reached() {
    let p = design_of(&[Router, Router, Switch, Server, Server], &[(0, 1), (1, 2), (2, 3), (2, 4)], &[]);
    let design = Design::new(&document(&p));
    let said = |d: usize| Ask::new(&design, &keys(&gone(d))).unwrap().sentence(&design);
    assert!(said(1).contains("3 devices no longer reach a router."), "{}", said(1));
    assert!(!said(1).contains("cut off"), "{}", said(1));
    assert!(!said(0).contains("reach a router"), "{}", said(0));
}
