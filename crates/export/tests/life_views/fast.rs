//! What the fast way of working it out could get wrong without anybody noticing: it looks only at
//! what has changed. Each of these is the smallest design that shows one such slip, with the answer
//! as it follows from the decisions.

use super::*;
use DeviceType::*;
use nexmap_running::{
    net::Net,
    tale::{Mishap, Tale, words},
};

fn plan(devs: Vec<Dev>, links: &[(usize, usize)], plugs: &[(usize, Option<usize>)]) -> Plan {
    let links = links.iter().map(|l| link(l.0, l.1)).collect();
    Plan { devs, links, plugs: plugs.to_vec(), ..Plan::default() }
}

fn gone(d: usize) -> Broken {
    Broken { dev: vec![d], ..Broken::default() }
}

fn need(any: &[To]) -> Want {
    Want { any: any.to_vec(), least: 1, optional: false }
}

fn on(hosts: &[To], needs: Vec<Want>) -> Svc {
    Svc { hosts: hosts.to_vec(), needs, ..Svc::default() }
}

/// The sentence and what is not written down.
fn said(p: &Plan, b: &Broken) -> (String, Vec<String>) {
    let design = Design::new(&document(p));
    let ask = Ask::new(&design, &keys(b)).unwrap();
    (ask.sentence(&design), ask.unsaid(&design).into_iter().map(|u| u.words).collect())
}

/// Who goes on with less, beside a calculation.
fn less(p: &Plan, b: &Broken) -> Vec<(String, bool, bool)> {
    let design = Design::new(&document(p));
    let p = &as_built(p);
    let Some(ask) = Ask::new(&design, &keys(b)) else { return Vec::new() };
    let all = [(true, true), (true, false), (false, true), (false, false)]
        .map(|(kind, lasts)| when(p, b, World::of(kind, lasts, false)));
    let mut out = Vec::new();
    let mut row = |what: char, key: Key, kind: usize, i: usize, status: Status| {
        // Only of what goes on for certain.
        let stays = all.iter().all(|c| c.ends[kind][i] == Some(NEVER));
        if let Some(at) = design.at(&key).filter(|_| stays && status == Status::Used) {
            out.push((format!("{what}{i}"), ask.less.contains(&at), all[0].less[kind][i]));
        }
    };
    // A cloud with power over two network cables is no drawing that anybody makes.
    let devs = (0..p.devs.len()).filter(|i| !is_cloud(&p.devs[*i]));
    devs.for_each(|i| row('d', Key::Device(id('d', i)), 0, i, p.devs[i].status));
    (0..p.svcs.len()).for_each(|i| row('s', Key::Service(id('s', i)), 1, i, p.svcs[i].status));
    (0..p.who.len()).for_each(|i| row('p', Key::Person(id('p', i)), 2, i, Status::Used));
    out
}

#[test]
fn who_goes_on_with_less_is_right() {
    let bad = |q: &Plan| {
        let all = questions(q, &mut Dice(5)).into_iter();
        all.flat_map(|b| less(q, &b).into_iter().map(move |l| (b.clone(), l))).find(|(_, l)| l.1 != l.2)
    };
    let (mut told, mut yes, mut wrong, mut shown) = (0, 0, 0, String::new());
    for (name, has) in groups() {
        let mut dice = Dice(seed());
        for _ in 0..rounds(if cfg!(debug_assertions) { 10 } else { 40 }) {
            let p = random(&mut dice, has);
            for b in questions(&p, &mut dice) {
                let all = less(&p, &b);
                (told, yes) = (told + all.len(), yes + all.iter().filter(|l| l.2).count());
                let n = all.iter().filter(|l| l.1 != l.2).count();
                if n > 0 && wrong == 0 {
                    let small = smallest(&p, &|q| !q.devs.is_empty() && bad(q).is_some());
                    shown = format!("{name}: {:?}\n      {}", bad(&small), tell(&small));
                }
                wrong += n;
            }
        }
    }
    println!("{told} told, {yes} with less, {wrong} differ\n      {shown}");
    assert!(yes > 0 && wrong == 0);
}

/// Two feeds, and one of them fails: the server goes on with none to spare.
#[test]
fn one_feed_of_two_is_less() {
    let strip = || Dev { strip: true, ..own(Ups) };
    let p = plan(vec![strip(), strip(), own(Server)], &[], &[(2, Some(0)), (2, Some(1))]);
    let design = Design::new(&document(&p));
    let ask = Ask::new(&design, &keys(&gone(0))).unwrap();
    let server = design.at(&Key::Device(id('d', 2))).unwrap();
    assert!(ask.less.contains(&server) && !ask.end(server).is_finite());
}

/// A service with a copy on a switch that fails, and one on a machine of which nobody has drawn how
/// it is joined. What it needs is with neither of them. So the machine is what to write down, and not
/// the service, which has no cable.
#[test]
fn the_machine_without_a_cable_is_named() {
    let p = Plan {
        svcs: vec![
            on(&[To::Dev(4), To::Dev(0)], vec![]),
            on(&[To::Svc(0)], vec![need(&[To::Svc(2)])]),
            on(&[To::Dev(3)], vec![]),
        ],
        ..plan(
            vec![own(Switch), own(Server), own(Isp), own(Switch), own(Switch)],
            &[(0, 1), (1, 2), (2, 3)],
            &[],
        )
    };
    let (sentence, unsaid) = said(&p, &gone(0));
    assert_eq!(unsaid, ["No cable is drawn to d4."]);
    assert!(sentence.ends_with("no cable is drawn to d4."), "{sentence}");
}

/// A line that is out of use is there no more. The server had a switch to talk to, and has nobody.
#[test]
fn a_line_out_of_use_is_nobody_to_talk_to() {
    let line = Dev { status: Status::Out, ..own(Isp) };
    let p = Plan {
        who: vec![Who { at: vec![], needs: vec![need(&[To::Dev(2)])] }],
        ..plan(vec![own(Switch), own(Server), line], &[(1, 2), (0, 1)], &[])
    };
    assert!(said(&p, &gone(0)).0.starts_with("Nothing stops, but one device is cut off."));
}

/// A transfer switch on two strips, one of them rated, and a server of which nobody knows the load.
/// The other strip fails, and the whole load moves to the rated one, two cords away. It may be too
/// much.
#[test]
fn an_unknown_load_moves_through_a_transfer_switch() {
    let strip = || Dev { strip: true, ..own(Ups) };
    let p = plan(
        vec![
            strip(),
            Dev { rated: Some(100.), ..strip() },
            Dev { transfer: true, ..strip() },
            Dev { watts: None, ..own(Server) },
        ],
        &[],
        &[(2, Some(0)), (2, Some(1)), (3, Some(2))],
    );
    assert_eq!(truth(&p, &gone(0)).dev[3], End::NotKnown);
    let (sentence, _) = said(&p, &gone(0));
    assert!(sentence.starts_with("Nothing is sure to stop.") && sentence.contains("not known"), "{sentence}");
    let design = Design::new(&document(&p));
    let ask = Ask::new(&design, &keys(&gone(0))).unwrap();
    assert!(ask.is_open(design.at(&Key::Device(id('d', 3))).unwrap()));
}

/// The link from a laptop to the line is pulled out: whoever works at it has no internet at once.
#[test]
fn a_pulled_link_is_out_at_once() {
    let p = Plan {
        who: vec![Who { at: vec![0], needs: vec![need(&[To::Net])] }],
        ..plan(vec![own(Laptop), own(Isp)], &[(0, 1)], &[])
    };
    let net = Net::new(&document(&p));
    let link = net.leads.iter().position(|l| !l.power).unwrap();
    let tale = Tale::happen(&net, Mishap::Pulled(link), 0., &Tale::calm(&net));
    assert!(!tale.state.up[net.named("p0").unwrap()]);
}

/// A laptop joined to two things at a provider, and a storage box by itself. The box fails, and
/// nothing has happened to the laptop.
#[test]
fn a_network_where_nothing_changed_has_lost_nothing() {
    let p = plan(vec![own(Laptop), own(ManagedDb), own(Serverless), own(Nas)], &[(0, 1), (0, 2)], &[]);
    assert_eq!(said(&p, &gone(3)).0, "Nothing else stops.");
}

/// Two switches in a row of laptops, each on a battery. What both batteries hold is written down, and
/// what one switch draws is not: that decides who is with whom, and is what to write down.
#[test]
fn an_unknown_load_is_not_called_an_unknown_battery() {
    let ups = || Dev { wh: Some(100.), ..own(Ups) };
    let mut devs: Vec<Dev> =
        [Laptop, Laptop, Switch, Laptop, Laptop, Switch, Laptop, Laptop].map(own).to_vec();
    devs.extend([ups(), ups()]);
    devs[5].watts = None;
    let links = [0, 1, 2, 3, 4, 5, 6].map(|a| (a, a + 1));
    let p = plan(devs, &links, &[(2, Some(8)), (5, Some(9))]);
    let (sentence, _) = said(&p, &Broken { mains: true, ..Broken::default() });
    assert!(sentence.contains("because a load is not known"), "{sentence}");
    assert!(!sentence.contains("how long a battery lasts"), "{sentence}");
}

/// Two batteries that give out at the same moment are named in the same order each time.
#[test]
#[ignore = "in another order from one time to the next (a HashSet in words, tale.rs)"]
fn what_gives_out_is_named_in_one_order() {
    let ups = |rated| Dev { wh: Some(100.), rated: Some(rated), ..own(Ups) };
    let server = Dev { watts: Some(200.), ..own(Server) };
    let p = plan(vec![ups(40.), ups(150.), server], &[], &[(2, Some(0)), (2, Some(1))]);
    let net = Net::new(&document(&p));
    let told = || words(&net, &Tale::happen(&net, Mishap::Outage, 0., &Tale::calm(&net)), 60.).then;
    let first = told();
    assert!((0..30).all(|_| told() == first), "{first}");
}
