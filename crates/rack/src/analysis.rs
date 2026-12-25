use std::collections::{HashMap, HashSet};

use nexmap_model::{Document, Id};

use crate::{
    Fleet,
    budget::{FleetBudget, RackBudget, rack_budget},
    cabling::Lanes,
    checks::{Finding, check_cabling},
    gear::Feed,
    health::Health,
    power::{FeedFailure, RackPower},
    suggestions::{Focus, Suggestion, suggest},
    trace::{Comparison, Wiring, compare},
};

/// What is known about one rack.
#[derive(Clone, Debug)]
pub struct RackReport {
    pub rack: Id,
    pub budget: RackBudget,
    pub power: RackPower,
    pub health: Health,
}

/// Everything there is to show about a document's racks.
#[derive(Clone, Debug)]
pub struct Analysis {
    /// In row order.
    pub racks: Vec<RackReport>,
    pub fleet: FleetBudget,
    /// What happens if feed A fails, then feed B.
    pub failures: [FeedFailure; 2],
    pub cabling: Vec<Finding>,
    /// The network diagram against the cabling.
    pub comparison: Comparison,
    pub lanes: Lanes,
    /// The most pressing first.
    pub suggestions: Vec<Suggestion>,
}

impl Analysis {
    pub fn rack(&self, id: &str) -> Option<&RackReport> {
        self.racks.iter().find(|r| r.rack.as_str() == id)
    }
}

/// Works out everything about a document's racks in one pass. It only reads, so
/// it can run on another thread from a clone.
pub fn analyse(document: &Document, focus: Focus) -> Analysis {
    let fleet = Fleet::new(document);
    let wiring = Wiring::new(document);
    let circuits = wiring.circuits();
    let cabling = check_cabling(&fleet, &wiring, &circuits);
    let comparison = compare(&fleet, circuits);
    let lanes = Lanes::new(&fleet);
    let counts = CableCounts::new(&fleet, &cabling);
    let leads = crate::power::leads(document);

    let racks: Vec<RackReport> = fleet
        .racks()
        .iter()
        .map(|rack| {
            let gear = fleet.gear_in(rack.id.as_str());
            let (budget, power) = (rack_budget(rack, gear), RackPower::with_leads(rack, gear, &leads));
            let [findings, cables, unmeasured] = counts.of(&rack.id);
            let health = Health::new(gear, &budget, &power, findings, cables, unmeasured);
            RackReport { rack: rack.id.clone(), budget, power, health }
        })
        .collect();
    let failures = Feed::BOTH.map(|feed| FeedFailure::new(feed, racks.iter().map(|r| &r.power)));
    let budget = FleetBudget::total(racks.iter().map(|r| &r.budget));
    let suggestions = suggest(&fleet, &racks, &cabling, &comparison, &lanes, focus);
    Analysis { racks, fleet: budget, failures, cabling, comparison, lanes, suggestions }
}

/// Findings, cables and cables without a length, for each rack. A run between two
/// racks counts in both, and a finding once in each rack it touches.
struct CableCounts<'a>(HashMap<&'a Id, [usize; 3]>);

impl<'a> CableCounts<'a> {
    fn new(fleet: &Fleet<'a>, findings: &[Finding]) -> Self {
        let mut out: HashMap<&Id, [usize; 3]> = HashMap::new();
        let rack_of = |device: &Id| {
            fleet.device(device).filter(|d| fleet.is_mounted(d)).and_then(|d| d.rack_id.as_ref())
        };
        for cable in fleet.document.rack_cables.iter() {
            let racks: HashSet<&Id> =
                [&cable.a_end, &cable.b_end].into_iter().filter_map(|e| rack_of(&e.device_id)).collect();
            for rack in racks {
                let counts = out.entry(rack).or_default();
                counts[1] += 1;
                counts[2] += usize::from(cable.length_ft.is_none());
            }
        }
        // A note says what to order or to check, and is no fault of the rack.
        for finding in findings.iter().filter(|f| !crate::checks::NOTES.contains(&f.code)) {
            let mut racks = HashSet::new();
            for object in &finding.objects {
                match fleet.document.rack_cables.get(object.as_str()) {
                    Some(c) => {
                        racks.extend([&c.a_end, &c.b_end].into_iter().filter_map(|e| rack_of(&e.device_id)));
                    }
                    None => racks.extend(rack_of(object)),
                }
            }
            for rack in racks {
                out.entry(rack).or_default()[0] += 1;
            }
        }
        Self(out)
    }

    fn of(&self, rack: &Id) -> [usize; 3] {
        self.0.get(rack).copied().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use nexmap_engine::LengthUnit;
    use nexmap_model::{DeviceType::*, Rack, *};

    use super::*;
    use crate::testing::*;

    #[test]
    fn a_finding_counts_once_in_each_rack_its_cable_touches() {
        let unit = |id: &str, rack: &str, vlan| {
            let mut d = with_ports(racked(id, Switch, 1, 1), 1);
            d.rack_id = Some(rack.into());
            d.interfaces[0].vlan = Some(vlan);
            d
        };
        let doc = document(
            [rack("r1", 42), rack("r2", 42), rack("r3", 42)],
            [unit("a", "r1", 1), unit("b", "r2", 2), unit("c", "r3", 3)],
            [cable("x", ("a", "a-0"), ("b", "b-0"))],
        );
        let analysis = analyse(&doc, Focus::default());
        let cabling = |r: &str| analysis.rack(r).unwrap().health.parts[2].score;
        assert_eq!([cabling("r1"), cabling("r2"), cabling("r3")], [0.75, 0.75, 1.]);
    }

    /// Damaged files are opened as they are, so nothing in here may trust them.
    #[test]
    fn a_thoroughly_damaged_document_is_analysed_without_harm() {
        for seed in 1..=60 {
            let mut dice = Dice(seed);
            let numbers = [i32::MIN, -5, 0, 1, 2, 7, 40, 1000, i32::MAX];
            let mut doc = Document::new("damaged");
            for i in 0..3 {
                let mut r = rack(&format!("r{i}"), numbers[dice.below(9)]);
                r.ru_height = numbers[dice.below(9)];
                r.depth_mm = [None, Some(-1.), Some(600.), Some(f64::MAX)][dice.below(4)];
                r.order = [None, Some(f64::MAX), Some(-0.)][dice.below(3)];
                doc.racks.insert(r);
            }
            for i in 0..40 {
                let kind = DeviceType::ALL[dice.below(DeviceType::ALL.len())].clone();
                let kind =
                    if dice.one_in(3) { [PatchPanel, Ups, Generic][dice.below(3)].clone() } else { kind };
                let mut d = with_ports(device(&format!("d{i}"), kind), dice.below(6));
                d.rack_id = Some(format!("r{}", dice.below(5)).into());
                d.ru = (!dice.one_in(8)).then(|| numbers[dice.below(9)]);
                d.ru_span = (!dice.one_in(8)).then(|| numbers[dice.below(9)]);
                d.mount = dice.one_in(3).then_some(Mount::Rail);
                d.side = dice.one_in(3).then_some(Face::Rear);
                d.bay = dice.one_in(3).then_some(Bay::Left);
                d.watts = [None, Some(-1.), Some(300.), Some(f64::MAX), Some(f64::NAN)][dice.below(5)];
                d.rated_watts = [None, Some(100.), Some(f64::MAX)][dice.below(3)];
                d.depth_mm = [None, Some(500.), Some(f64::INFINITY)][dice.below(3)];
                d.power_feed = [None, Some(PowerFeed::Both), Some("C".into())][dice.below(3)].clone();
                d.rack_accessory = dice.one_in(6).then_some(RackAccessory::CableManager);
                d.airflow = dice.one_in(4).then_some(Airflow::RearToFront);
                for p in 0..d.interfaces.len() {
                    let other = format!("d{}-{}", if dice.one_in(3) { 99 } else { i }, dice.below(6));
                    d.interfaces[p].through_to = dice.one_in(2).then(|| other.as_str().into());
                }
                doc.devices.insert(d);
            }
            let end = |dice: &mut Dice| {
                let d = dice.below(45);
                at(&format!("d{d}"), &format!("d{d}-{}", dice.below(6)))
            };
            for i in 0..60 {
                let (a, b) = (end(&mut dice), end(&mut dice));
                doc.links.insert(Link {
                    source_iface_id: Some(a.iface_id.clone()),
                    ..link(&format!("l{i}"), a.device_id.as_str(), b.device_id.as_str())
                });
                let length_ft = [None, Some(f64::NAN)][dice.below(2)];
                doc.rack_cables.insert(RackCable {
                    id: format!("c{i}").into(),
                    length_ft,
                    ..RackCable::new(a, b, "")
                });
            }
            exercise(&mut doc);
        }
    }

    /// Runs everything the crate offers over a document.
    fn exercise(doc: &mut Document) {
        use crate::{cabling::*, faceplate::*, onto_diagram, parts_list, patching, placement, schedules::*};
        let focus = Focus { rack: Some("r1"), device: Some("d3") };
        let analysis = analyse(doc, focus);
        for report in &analysis.racks {
            assert!(report.health.score <= 100);
            for device in doc.devices.iter() {
                for failure in &analysis.failures {
                    report.power.fate(&device.id, failure);
                }
            }
        }
        let fleet = Fleet::new(doc);
        let row = crate::layout::Row::new(&fleet);
        for path in cable_paths(&fleet, &row) {
            assert!(path.points.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
        }
        for scope in [Scope::All, Scope::Rack("r0")] {
            cable_rows(doc, scope, LengthUnit::Feet);
            power_cord_rows(doc, scope);
            power_source_rows(doc, scope);
            bill_of_materials(doc, scope);
        }
        for device in doc.devices.iter() {
            face_seen(device, crate::Side::Front, Detail::Full);
        }
        crate::search::find(doc, "d1");
        placement::unplaced(doc);
        if let Some(space) = placement::Space::in_document(doc, "r2") {
            parts_list::plan(&space, &parts_list::parse("2x server\nPDU\nvertical cable manager").unwrap());
        }
        patching::plan_patches(doc, LengthUnit::Metres).apply(doc);
        onto_diagram::plan(doc).apply(doc);
        for suggestion in analysis.suggestions {
            if let Some(fix) = suggestion.fix {
                fix.apply(doc, LengthUnit::Metres);
            }
        }
        analyse(doc, focus);
    }

    /// Run with `cargo test --release -p nexmap-rack -- --ignored --nocapture`.
    #[test]
    #[ignore = "a timing, not a check"]
    fn time_fifty_full_racks_with_two_thousand_cables() {
        let doc = full_racks(50, 2000);
        println!(
            "{} racks, {} devices, {} cables, {} links",
            doc.racks.len(),
            doc.devices.len(),
            doc.rack_cables.len(),
            doc.links.len()
        );
        let time = |what: &str, mut run: Box<dyn FnMut() + '_>| {
            let mut times: Vec<_> = (0..20)
                .map(|_| {
                    let start = std::time::Instant::now();
                    run();
                    start.elapsed()
                })
                .collect();
            times.sort();
            println!("{what}: median {:?}, slowest {:?}", times[10], times[19]);
        };
        time("analyse", Box::new(|| drop(analyse(&doc, Focus::default()))));
        let fleet = Fleet::new(&doc);
        let row = crate::layout::Row::new(&fleet);
        time("cable paths", Box::new(|| drop(crate::cabling::cable_paths(&fleet, &row))));
        for detail in [crate::faceplate::Detail::Full, crate::faceplate::Detail::Low] {
            let draw = || {
                doc.devices.iter().for_each(|d| drop(crate::faceplate::face(d, crate::Side::Front, detail)))
            };
            time(&format!("all faces, {detail:?}"), Box::new(draw));
        }
        time(
            "cable schedule",
            Box::new(|| {
                drop(crate::schedules::cable_rows(&doc, crate::schedules::Scope::All, LengthUnit::Feet))
            }),
        );
    }

    /// Racks full from top to bottom, cabled at random within and between them.
    fn full_racks(racks: usize, cables: usize) -> Document {
        let mut doc = Document::new("large");
        let mut dice = Dice(11);
        for r in 0..racks {
            let id = format!("r{r}");
            doc.racks.insert(Rack {
                id: id.as_str().into(),
                depth_mm: Some(900.),
                max_watts: Some(20_000.),
                ..rack(&id, 42)
            });
            for ru in 1..=42 {
                let kind = match ru {
                    42 | 41 => "patch-48",
                    40 | 30 | 20 => "cable-mgr",
                    31..=39 => "sw-48",
                    _ => "server-1u",
                };
                let mut d = crate::catalogue::gear(kind).unwrap().device(format!("{id}-u{ru}"), "l".into());
                d.id = format!("{id}-u{ru}").into();
                (d.rack_id, d.ru, d.power_feed) = (Some(id.as_str().into()), Some(ru), Some(PowerFeed::Both));
                if d.device_type == PatchPanel {
                    crate::trace::wire_panel(&mut d);
                }
                doc.devices.insert(d);
            }
            for feed in [PowerFeed::A, PowerFeed::B] {
                let mut s = Device {
                    rated_amps: Some(32.),
                    rated_volts: Some(230.),
                    ..strip(&format!("{id}-pdu-{feed}"), feed, 42, 42)
                };
                s.rack_id = Some(id.as_str().into());
                doc.devices.insert(s);
            }
        }
        let ports: Vec<PortRef> = doc
            .devices
            .iter()
            .filter(|d| matches!(d.device_type, Switch | Server | PatchPanel))
            .flat_map(|d| {
                d.interfaces.iter().map(|i| PortRef { device_id: d.id.clone(), iface_id: i.id.clone() })
            })
            .collect();
        let mut used = HashSet::new();
        while doc.rack_cables.len() < cables {
            let (a, b) = (dice.below(ports.len()), dice.below(ports.len()));
            if a != b && !used.contains(&a) && !used.contains(&b) {
                used.extend([a, b]);
                let (a, b) = (ports[a].clone(), ports[b].clone());
                doc.links.insert(Link::new(a.device_id.clone(), b.device_id.clone(), "l".into()));
                doc.rack_cables.insert(RackCable::new(a, b, "#000"));
            }
        }
        doc
    }
}
