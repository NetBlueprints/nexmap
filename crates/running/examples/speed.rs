//! How long an answer takes: one alone, and what carries the most, for the largest design that comes
//! with the program and for one of 5,000 devices. Run it with `--release`.

use std::time::Instant;

use nexmap_model::{Device, DeviceType, Document, Id, Link, Need, Plug, Service, Target};
use nexmap_running::plan::{Ask, Design, Weights};

/// A line, a firewall, switches, and machines on them, two thirds of them on a UPS. Nobody has
/// written down what every fifth draws, nor what every other battery holds.
fn large(count: usize) -> Document {
    let mut document = Document::new("Large");
    let layer = document.layers.at(0).expect("a layer").id.clone();
    let switches = count / 40;
    let kind = |i: usize| match i {
        0 => DeviceType::Isp,
        1 => DeviceType::Firewall,
        _ if i < 2 + switches => DeviceType::Switch,
        _ if i.is_multiple_of(50) => DeviceType::Ups,
        _ => DeviceType::Server,
    };
    let mut ids: Vec<Id> = Vec::new();
    for i in 0..count {
        let mut device = Device { name: format!("d{i}"), ..Device::new(kind(i), 0., 0., layer.clone()) };
        let is_ups = kind(i) == DeviceType::Ups;
        device.watts = (i % 5 > 0 && !is_ups).then_some(50.);
        device.battery_wh = (is_ups && i % 100 > 0).then_some(200. + i as f64);
        device.rated_watts = is_ups.then_some(3000.);
        ids.push(device.id.clone());
        document.devices.insert(device);
    }
    let power: Vec<usize> = (0..count).filter(|i| kind(*i) == DeviceType::Ups).collect();
    for i in (1..count).filter(|i| kind(*i) != DeviceType::Ups) {
        let to = match i {
            1 => 0,
            _ if i < 2 + switches => 1,
            _ => 2 + i % switches,
        };
        document.links.insert(Link::new(ids[to].clone(), ids[i].clone(), layer.clone()));
        if i % 3 > 0 {
            document.plugs.insert(Plug::new(ids[i].clone(), Some(ids[power[i % power.len()]].clone())));
        }
    }
    let machines: Vec<usize> = (2 + switches..count).filter(|i| kind(*i) != DeviceType::Ups).collect();
    let mut services: Vec<Id> = Vec::new();
    for i in 0..count / 5 {
        let mut service = Service::new(format!("s{i}"));
        service.runs_on = vec![Target::device(ids[machines[i * 5 % machines.len()]].clone())];
        let need = if i > 3 { Target::service(services[i / 2].clone()) } else { Target::internet() };
        service.needs = vec![Need::new(vec![need])];
        services.push(service.id.clone());
        document.services.insert(service);
    }
    document
}

fn main() {
    let hall =
        nexmap_running::sizes::ALL.iter().find(|(name, _)| name.starts_with("8-")).expect("the hall").1();
    for (name, document) in [("the data hall", hall), ("5,000 devices", large(5000))] {
        let began = Instant::now();
        let design = Design::new(&document);
        let read = began.elapsed();
        let mut times: Vec<_> = design
            .things
            .iter()
            .step_by(7)
            .filter_map(|thing| {
                let began = Instant::now();
                Ask::new(&design, std::slice::from_ref(&thing.key))?;
                Some(began.elapsed())
            })
            .collect();
        times.sort_unstable();
        let began = Instant::now();
        let all = Weights::new(&design, &Default::default()).map_or(0, |w| w.all.len());
        println!(
            "{name}: read in {read:.1?}; one answer {:.2?}, {:.2?} at most; what carries the most {:.1?}, {all} lines",
            times[times.len() / 2],
            times[times.len() - 1],
            began.elapsed()
        );
    }
}
