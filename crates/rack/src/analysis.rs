use std::collections::{HashMap, HashSet};

use nexmap_engine::LengthUnit;
use nexmap_model::{Document, Id};

use crate::{
    Fleet,
    budget::{FleetBudget, RackBudget, rack_budget},
    cabling::{Lanes, Lengths},
    checks::{Finding, check_cabling},
    gear::Feed,
    health::{Cables, Health},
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
    let counts = CableCounts::new(&fleet, &cabling, &comparison);
    let power = crate::power::of_racks(document);

    let racks: Vec<RackReport> = fleet
        .racks()
        .iter()
        .zip(power)
        .map(|(rack, power)| {
            let gear = fleet.gear_in(rack.id.as_str());
            let budget = rack_budget(rack, gear);
            let health = Health::new(gear, &budget, &power, counts.of(&rack.id));
            RackReport { rack: rack.id.clone(), budget, power, health }
        })
        .collect();
    let failures = Feed::BOTH.map(|feed| FeedFailure::new(feed, racks.iter().map(|r| &r.power)));
    let budget = FleetBudget::total(racks.iter().map(|r| &r.budget));
    let suggestions = suggest(&fleet, &racks, &cabling, &comparison, &lanes, focus);
    Analysis { racks, fleet: budget, failures, cabling, comparison, lanes, suggestions }
}

/// The gear that has no power even now, rack by rack. It is the same that the score and the test
/// of a feed find, for whoever does not look at the racks.
pub fn without_power(document: &Document) -> Vec<Id> {
    crate::power::of_racks(document).iter().flat_map(RackPower::dark_now).collect()
}

/// What there is to say about the cables of each rack. A run or a link between two racks
/// counts in both, and a finding once in each rack it touches.
struct CableCounts<'a>(HashMap<&'a Id, Cables>);

impl<'a> CableCounts<'a> {
    fn new(fleet: &Fleet<'a>, findings: &[Finding], comparison: &Comparison) -> Self {
        let mut out: HashMap<&Id, Cables> = HashMap::new();
        let rack_of = |device: &Id| {
            fleet.device(device).filter(|d| fleet.is_mounted(d)).and_then(|d| d.rack_id.as_ref())
        };
        let lengths = Lengths::new(fleet, LengthUnit::default());
        for cable in fleet.document.rack_cables.iter() {
            // To a phone in a room, or to another room, nobody can tell from the racks how long it is.
            let is_missing =
                cable.length_ft.is_none() && lengths.between(&cable.a_end, &cable.b_end).is_some();
            let racks: HashSet<&Id> =
                [&cable.a_end, &cable.b_end].into_iter().filter_map(|e| rack_of(&e.device_id)).collect();
            for rack in racks {
                let counts = out.entry(rack).or_default();
                counts.cables += 1;
                counts.unmeasured += usize::from(is_missing);
            }
        }
        let with = comparison.cabled.iter().chain(&comparison.moved).chain(&comparison.elsewhere);
        let cabled =
            with.map(|(id, _)| (id, false)).chain(comparison.left_over.iter().map(|(id, _)| (id, true)));
        for (id, without) in cabled.chain(comparison.not_cabled.iter().map(|(id, _)| (id, true))) {
            let Some(link) = fleet.document.links.get(id.as_str()) else { continue };
            let racks: HashSet<&Id> =
                [&link.source_id, &link.target_id].into_iter().filter_map(rack_of).collect();
            for rack in racks {
                let counts = out.entry(rack).or_default();
                counts.links += 1;
                counts.uncabled += usize::from(without);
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
                out.entry(rack).or_default().findings += 1;
            }
        }
        Self(out)
    }

    fn of(&self, rack: &Id) -> Cables {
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
        let cabling = |r: &str| analysis.rack(r).unwrap().health.parts.last().unwrap().score;
        assert_eq!([cabling("r1"), cabling("r2"), cabling("r3")], [0.75, 0.75, 1.]);
    }

    /// What the suggestions say of links without a cable, the score says too.
    #[test]
    fn a_link_that_no_cable_carries_counts_in_the_racks_at_its_ends() {
        let unit = |id: &str, rack: &str| Device { rack_id: Some(rack.into()), ..racked(id, Switch, 1, 1) };
        let mut doc = document(
            [rack("r1", 42), rack("r2", 42), rack("r3", 42)],
            [unit("a", "r1"), unit("b", "r2"), unit("c", "r3")],
            [],
        );
        doc.links.insert(link("l", "a", "b"));
        let analysis = analyse(&doc, Focus::default());
        assert!(analysis.suggestions.iter().any(|s| s.title.contains("no cabling")));
        let cabling = |r: &str| analysis.rack(r).unwrap().health.parts.last().unwrap().clone();
        assert_eq!((cabling("r1").percent(), cabling("r2").percent()), (0, 0));
        assert_eq!(cabling("r1").note, "1 link on this rack has no cabling.");
        assert_eq!(cabling("r3").percent(), 100);
    }

    #[test]
    fn health_names_cabling_on_one_rack_and_suggestions_name_the_design() {
        let mut doc = document(
            [rack("r1", 42), rack("r2", 42)],
            [
                racked("a", Switch, 1, 1),
                racked("b", Switch, 2, 1),
                Device { rack_id: Some("r2".into()), ..racked("c", Switch, 1, 1) },
                Device { rack_id: Some("r2".into()), ..racked("d", Switch, 2, 1) },
            ],
            [],
        );
        doc.links.insert(link("ab", "a", "b"));
        doc.links.insert(link("cd", "c", "d"));

        let analysis = analyse(&doc, Focus { rack: Some("r1"), device: None });
        let cabling = analysis.rack("r1").unwrap().health.parts.last().unwrap();
        assert_eq!(cabling.note, "1 link on this rack has no cabling.");
        let suggestion = analysis.suggestions.iter().find(|s| s.id == crate::suggestions::UNCABLED);
        assert_eq!(suggestion.map(|s| s.title.as_str()), Some("2 links across the design have no cabling"));
    }

    /// Holds one document to the promise that the score, the suggestions and the test of a
    /// feed say the same.
    fn agrees(doc: &Document, what: &str) {
        use crate::{
            health::Part,
            suggestions::{Severity, Topic},
        };
        let analysis = analyse(doc, Focus::default());
        for report in &analysis.racks {
            let health = &report.health;
            let Some(part) = health.parts.iter().find(|p| p.part == Part::Redundancy) else {
                assert!(health.score.is_none());
                continue;
            };
            let dark: Vec<_> =
                Feed::BOTH.iter().flat_map(|f| FeedFailure::new(*f, [&report.power]).dark).collect();
            let says = format!("{what}: {} {health:?} {dark:?}", report.rack);
            let calm = health.biggest_risk().starts_with("No risks") || health.score == Some(100);
            assert!(!calm || dark.is_empty(), "{says}");
            assert_eq!(part.score >= 1. || part.percent() == 100, part.score >= 1., "{says}");
            assert!(part.score < 1. || dark.is_empty(), "{says}");
            for (device, _) in &dark {
                let told = analysis.suggestions.iter().any(|s| {
                    s.topic == Topic::Power
                        && s.severity <= Severity::Warn
                        && (s.objects.contains(device) || s.rack.as_ref() == Some(&report.rack))
                });
                assert!(told, "nothing is said about {device} in {says}");
            }
        }
    }

    #[test]
    fn a_rack_without_risks_loses_nothing_when_a_feed_fails() {
        use crate::rooms::ready;
        // Whatever can be started from.
        for ready in ready() {
            agrees(&ready.document(LengthUnit::Metres), ready.key());
        }
        // Each kind of device as it is drawn, alone in a rack: no watts, no feed, no parts.
        for kind in DeviceType::ALL {
            let drawn = racked("d", kind.clone(), 3, 1);
            agrees(&document([rack("r1", 12)], [drawn], []), &format!("{kind:?}"));
        }
        // Mixed racks: with strips and UPS units or none, rated or not, and gear that says
        // much, little or nothing about its power.
        for seed in 1..=4000 {
            let mut dice = Dice(seed);
            let feeds = [None, Some(PowerFeed::A), Some(PowerFeed::B), Some(PowerFeed::Both)];
            let mut gear = Vec::new();
            for i in 0..dice.below(4) {
                let feed = [PowerFeed::A, PowerFeed::B][dice.below(2)].clone();
                let outlets = 1 + dice.below(6);
                gear.push(Device {
                    rated_amps: [None, Some(2.), Some(30.)][dice.below(3)],
                    rated_volts: Some(230.),
                    ..strip(&format!("p{i}"), feed, outlets, 42)
                });
            }
            for i in 0..dice.below(3) {
                gear.push(Device {
                    power_feed: feeds[dice.below(4)].clone(),
                    rated_watts: [None, Some(300.), Some(9000.)][dice.below(3)],
                    ..racked(&format!("u{i}"), Ups, 1 + i as i32, 1)
                });
            }
            for i in 0..1 + dice.below(6) {
                let kind = [Switch, Server, PatchPanel, Generic, Firewall, Camera][dice.below(6)].clone();
                let part = |dice: &mut Dice, n: usize| DevicePart {
                    id: format!("s{n}").into(),
                    feed: feeds[dice.below(3)].clone(),
                    watts: [None, Some(500.)][dice.below(2)],
                    ..DevicePart::new(PartKind::Supply)
                };
                let count = if dice.one_in(2) { 0 } else { dice.below(4) };
                gear.push(Device {
                    watts: [None, Some(120.), Some(900.)][dice.below(3)],
                    power_feed: feeds[dice.below(4)].clone(),
                    parts: (0..count).map(|n| part(&mut dice, n)).collect(),
                    redundancy: [None, Some(Redundancy::None), Some(Redundancy::OneSpare)][dice.below(3)]
                        .clone(),
                    ..racked(&format!("d{i}"), kind, 10 + i as i32, 1)
                });
            }
            agrees(&document([rack("r1", 42)], gear, []), &format!("seed {seed}"));
        }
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
            assert!(report.health.score.is_none_or(|s| s <= 100));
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
            bill_of_materials(doc, scope, LengthUnit::Metres);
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
        time("the room", Box::new(|| drop(crate::solid::Room::new(&doc, None))));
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
