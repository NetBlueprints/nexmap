//! The speed budget: 5,000 devices and 10,000 links validate in under 50 ms.
//!
//! Run with `cargo test --release -p nexmap-engine --test speed -- --nocapture`.
//! Debug builds check only that the answers are right.

#![allow(clippy::unwrap_used)]

use std::time::{Duration, Instant};

use nexmap_engine::{Code, analyze_health, rules, validate};
use nexmap_model::*;

const BUDGET: Duration = Duration::from_millis(50);

/// Switches in racks, each with 24 ports, several links and two addresses, plus
/// a full IP plan. Every hundredth address is a repeat, so there is work to report.
fn large_design() -> Document {
    let mut document = Document::new("Large");
    let layer = document.layers.at(0).unwrap().id.clone();
    for i in 0..500 {
        let gateway = Some(format!("10.{}.{}.1", i / 256, i % 256));
        let cidr = format!("10.{}.{}.0/24", i / 256, i % 256);
        document.subnets.insert(Subnet { id: format!("s{i}").into(), gateway, ..Subnet::new(cidr) });
        document.vlans.insert(Vlan { id: format!("v{i}").into(), ..Vlan::new(i + 1, "x") });
        document.racks.insert(Rack { id: format!("r{i}").into(), ..Rack::new(format!("R{i}"), 42) });
    }
    for i in 0..5_000 {
        let address = |host| format!("10.{}.{}.{host}/24", i % 500 / 256, i % 500 % 256);
        let mut interfaces: Vec<Interface> = (0..24)
            .map(|p| Interface { id: format!("p{i}-{p}").into(), ..Interface::new(format!("Gi1/0/{p}")) })
            .collect();
        interfaces[0].ip = Some(address(if i % 100 == 0 { 10 } else { 100 + i / 500 }));
        document.devices.insert(Device {
            id: format!("d{i}").into(),
            name: format!("sw-{i}"),
            role: Some(["core", "access", "camera"][i % 3].into()),
            management_ip: Some(address(10 + i / 500)),
            rack_id: Some(format!("r{}", i % 500).into()),
            ru: Some(1 + (i / 500) as i32 * 2),
            ru_span: Some(2),
            interfaces,
            ..Device::new(DeviceType::Switch, 0., 0., layer.clone())
        });
    }
    for i in 0..10_000 {
        let (a, b) = (i % 5_000, (i * 7 + 1) % 5_000);
        let port = |device| Some(format!("p{device}-{}", i / 5_000 + 2).into());
        document.links.insert(Link {
            id: format!("l{i}").into(),
            source_iface_id: port(a),
            target_iface_id: port(b),
            ..Link::new(format!("d{a}").into(), format!("d{b}").into(), layer.clone())
        });
    }
    document.invariants = rules::BuiltIn::ALL.iter().map(|rule| rule.id().into()).collect();
    document
}

/// The middle of several runs, so one interruption does not decide.
fn time<T>(what: &str, work: impl Fn() -> T) -> Duration {
    let mut runs: Vec<Duration> = (0..15)
        .map(|_| {
            let start = Instant::now();
            std::hint::black_box(work());
            start.elapsed()
        })
        .collect();
    runs.sort();
    println!(
        "{what}: {:.1} ms (slowest {:.1} ms)",
        runs[7].as_secs_f64() * 1e3,
        runs[14].as_secs_f64() * 1e3
    );
    runs[7]
}

#[test]
fn a_very_large_design_is_checked_within_budget() {
    let document = large_design();
    assert_eq!((document.devices.len(), document.links.len()), (5_000, 10_000));
    assert!(validate(&document).iter().any(|issue| issue.code == Code::DuplicateIp));

    let validation = time("validate", || validate(&document));
    let health = time("health", || analyze_health(&document));
    let evaluation = time("rules", || rules::evaluate(&document));
    let suggestion = time("suggestions", || rules::suggest_rules(&document));
    if !cfg!(debug_assertions) {
        assert!(validation < BUDGET, "validation took {validation:?}");
        assert!(health < BUDGET && evaluation < BUDGET, "{health:?} {evaluation:?}");
        assert!(suggestion < 4 * BUDGET, "suggestions took {suggestion:?}");
    }
}
