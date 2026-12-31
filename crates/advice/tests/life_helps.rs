//! What "What helps most" says is lost today and with a change, beside what Lifelines says.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;

use nexmap_advice::{Scope, Trouble, look};
use nexmap_model::*;
use nexmap_running::plan::{Ask, Design, Is, Key};

fn lost(doc: &Document, id: &Id) -> BTreeSet<Id> {
    let design = Design::new(doc);
    let Some(ask) = Ask::new(&design, &[Key::Device(id.clone())]) else { return Default::default() };
    let gone = (0..design.things.len()).filter(|i| ask.end(*i).is_finite() || ask.cut.contains(i));
    let _ = Is::People(0);
    gone.filter_map(|i| design.things[i].key.device().cloned()).filter(|d| d != id).collect()
}

#[test]
#[ignore = "prints"]
fn helps_beside_lifelines() {
    let mut all: Vec<(String, Document)> =
        nexmap_running::sizes::ALL.iter().map(|(n, m)| (n.to_string(), m())).collect();
    all.push(("example office".into(), nexmap_running::examples::office()));
    all.push(("example home".into(), nexmap_running::examples::home()));
    for (name, doc) in all {
        let advice = look(&doc, Scope::Everything, &|| false, &mut |_| {}).unwrap();
        println!("== {name}: {:?}", advice.notes);
        for line in &advice.lines {
            println!("   {} | {}", line.title, line.says);
            if let Trouble::Device(id) = &line.trouble {
                let mut then = doc.clone();
                line.change.apply(&mut then, Default::default());
                println!(
                    "      helps: {} -> {}; lifelines: {} -> {}",
                    line.before,
                    line.after,
                    lost(&doc, id).len(),
                    lost(&then, id).len()
                );
            }
        }
    }
}

/// "Add a backup" beside a device whose far side only stands at a provider.
#[test]
fn a_backup_counts_only_a_side_with_something_of_ours() {
    use DeviceType::*;
    let helps = |kinds: &[DeviceType], links: &[(usize, usize)], at: usize| {
        let mut doc = Document::new("Made up");
        let layer = doc.layers.at(0).unwrap().id.clone();
        let ids: Vec<Id> = kinds
            .iter()
            .map(|kind| {
                let device = Device::new(kind.clone(), 0., 0., layer.clone());
                let id = device.id.clone();
                doc.devices.insert(device);
                id
            })
            .collect();
        for (a, b) in links {
            doc.links.insert(Link::new(ids[*a].clone(), ids[*b].clone(), layer.clone()));
        }
        nexmap_advice::Twins::new(&doc).help(&ids[at])
    };
    // Nothing of ours is behind the firewall.
    assert!(!helps(&[Isp, Firewall, ManagedDb], &[(0, 1), (1, 2)], 1));
    assert!(!helps(&[Isp, Firewall, Vpc, ManagedDb], &[(0, 1), (1, 2), (2, 3)], 1));
    // A server behind it, beside the database and behind a cloud network.
    assert!(helps(&[Isp, Firewall, ManagedDb, Server], &[(0, 1), (1, 2), (1, 3)], 1));
    assert!(helps(&[Isp, Firewall, Vpc, Server], &[(0, 1), (1, 2), (2, 3)], 1));
    // The way out is at a provider, and counts as one.
    assert!(helps(&[InternetGateway, Firewall, Server], &[(0, 1), (1, 2)], 1));
}

/// A made-up network of gear of ours and of things at a provider.
fn made_up(next: &mut impl FnMut(usize) -> usize) -> Document {
    use DeviceType::*;
    let kinds = [
        Isp,
        Router,
        Firewall,
        Switch,
        Switch,
        Server,
        Server,
        Laptop,
        Cloud,
        Vpc,
        CloudSubnet,
        InternetGateway,
        NatGateway,
        RouteTable,
        SecurityGroup,
        ManagedDb,
        Serverless,
        Cdn,
        Modem,
        LoadBalancer,
    ];
    let mut doc = Document::new("Made up");
    let layer = doc.layers.at(0).unwrap().id.clone();
    let mut ids: Vec<Id> = Vec::new();
    for n in 0..3 + next(7) {
        let mut device = Device::new(kinds[next(kinds.len())].clone(), n as f64 * 200., 0., layer.clone());
        (device.id, device.name) = (format!("d{n}").as_str().into(), format!("d{n}"));
        if n > 0 && next(8) > 0 {
            doc.links.insert(Link::new(ids[next(n)].clone(), device.id.clone(), layer.clone()));
        }
        ids.push(device.id.clone());
        doc.devices.insert(device);
    }
    if next(3) == 0 {
        let (a, b) = (next(ids.len()), next(ids.len()));
        if a != b {
            doc.links.insert(Link::new(ids[a].clone(), ids[b].clone(), layer));
        }
    }
    doc
}

/// What an advice says is lost, beside the stress test, with things at a provider in the design. And
/// the marks for what a rule cannot lose, beside the rule asked without it.
#[test]
fn numbers_beside_the_stress_test_with_a_provider() {
    use nexmap_engine::rules::{BuiltIn, device_stakes, evaluate, supports};
    use nexmap_plan::blast::{StressTest, Target};
    let mut state = std::env::var("SEED").map_or(9091, |s| s.parse::<u64>().unwrap());
    let mut next = |below: usize| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (state >> 33) as usize % below
    };
    let rounds = std::env::var("ROUNDS").map_or(400, |s| s.parse().unwrap());
    let tell = |doc: &Document| {
        let devices: Vec<_> = doc.devices.iter().map(|d| format!("{} {}", d.id, d.device_type)).collect();
        let links: Vec<_> = doc.links.iter().map(|l| format!("{}-{}", l.source_id, l.target_id)).collect();
        format!("{devices:?} {links:?}")
    };
    let (mut lines, mut marks, mut wrong) = (0, 0, Vec::new());
    for _ in 0..rounds {
        let mut doc = made_up(&mut next);
        let isolated = |doc: &Document, trouble: &Trouble| {
            let test = StressTest::new(doc);
            match trouble {
                Trouble::Device(id) => test.fail([id], &Target::AnyExit).isolated.len(),
                Trouble::Links(ids) => {
                    test.cut(&ids.iter().cloned().collect(), &Target::AnyExit).isolated.len()
                }
                Trouble::Feed(_) => 0,
            }
        };
        for line in look(&doc, Scope::Everything, &|| false, &mut |_| {}).unwrap().lines {
            if matches!(line.trouble, Trouble::Feed(_)) {
                continue;
            }
            let mut then = doc.clone();
            line.change.apply(&mut then, Default::default());
            let is = (isolated(&doc, &line.trouble), isolated(&then, &line.trouble));
            lines += 1;
            if is != (line.before, line.after) {
                wrong.push(format!(
                    "{}: {:?}, is {is:?}: {}",
                    line.says,
                    (line.before, line.after),
                    tell(&doc)
                ));
            }
        }
        doc.invariants.push(BuiltIn::NoSinglePointOfFailure.id().into());
        let marked = supports(&doc, &evaluate(&doc));
        for id in doc.devices.ids() {
            marks += 1;
            let holds = !device_stakes(&doc, id).holds_up.is_empty();
            if holds != marked.contains_key(id) {
                wrong.push(format!("{id} is marked {}, asked {holds}: {}", !holds, tell(&doc)));
            }
        }
    }
    println!("== {lines} lines, {marks} marks, {} wrong", wrong.len());
    wrong.sort_by_key(String::len);
    assert!(wrong.is_empty(), "{:#?}", &wrong[..wrong.len().min(6)]);
}
