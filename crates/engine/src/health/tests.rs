use super::*;
use crate::testing::{Design, names};

fn redundancy(design: &Design, from: &str, to: &str) -> (usize, Vec<String>) {
    let answer = path_redundancy(&design.0, from, to);
    (answer.paths, answer.critical_links.iter().map(Id::to_string).collect())
}

#[test]
fn the_middle_of_a_chain_is_a_single_point_and_its_links_are_critical() {
    let design = Design::switches(&["a", "b", "c"]).links(&[("a", "b"), ("b", "c")]);
    let report = analyze_health(&design.0);
    assert_eq!(names(&report.single_points), ["b"]);
    assert_eq!(names(&report.critical_links), ["a-b", "b-c"]);
    assert_eq!((report.score, report.segments), (75, 1));
    assert_eq!(report.issues[0].message, "b is a single point of failure. Losing it cuts off 2 devices.");
}

#[test]
fn a_ring_is_sound() {
    let design = Design::switches(&["a", "b", "c"]).links(&[("a", "b"), ("b", "c"), ("c", "a")]);
    let report = analyze_health(&design.0);
    assert_eq!((report.score, report.issues.len(), report.critical_links.len()), (100, 0, 0));
}

#[test]
fn parallel_links_are_not_critical_but_their_device_still_is() {
    let design = Design::switches(&["a", "b", "c"]).links(&[("a", "b"), ("a", "b"), ("b", "c")]);
    let report = analyze_health(&design.0);
    assert_eq!(names(&report.critical_links), ["b-c"]);
    assert_eq!(names(&report.single_points), ["b"]);
}

#[test]
fn separate_pieces_are_counted_without_unlinked_devices() {
    let design = Design::switches(&["a", "b", "c", "d", "alone"]).links(&[
        ("a", "b"),
        ("c", "d"),
        ("a", "gone"),
        ("a", "a"),
    ]);
    let report = analyze_health(&design.0);
    assert_eq!((report.segments, report.score), (2, 90));
    assert_eq!(report.issues[0].code, Code::Fragmented);
}

#[test]
fn a_very_long_chain_does_not_overflow_the_stack() {
    let ids: Vec<String> = (0..100_000).map(|i| i.to_string()).collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let design = ids.windows(2).fold(Design::switches(&ids), |design, pair| design.link(pair[0], pair[1]));
    let report = analyze_health(&design.0);
    assert_eq!((report.single_points.len(), report.score), (99_998, 0));
}

/// Ten desks on one switch each way: what one loss does decides, not how many boxes there are.
#[test]
fn many_small_risks_do_not_outweigh_one_large_one() {
    use DeviceType::*;
    let mut office = Design::new();
    for (kind, id) in [(Isp, "isp-1"), (Isp, "isp-2"), (Firewall, "fw-1"), (Firewall, "fw-2")] {
        office = office.device(kind, id, |_| {});
    }
    let mut links = vec![("isp-1", "fw-1"), ("isp-2", "fw-2"), ("fw-1", "fw-2")];
    let names: Vec<(String, String)> = (0..40).map(|i| (format!("sw-{i}"), format!("pc-{i}"))).collect();
    for (switch, desk) in &names {
        office = office.device(Switch, switch, |_| {}).device(EndUser, desk, |_| {});
        links.extend([("fw-1", switch.as_str()), ("fw-2", switch), (switch, desk)]);
    }
    let sound = analyze_health(&office.links(&links).0);
    assert_eq!((sound.single_points.len(), sound.score), (40, 87));

    let home = Design::new()
        .device(Isp, "isp", |_| {})
        .device(Router, "router", |_| {})
        .device(EndUser, "pc", |_| {})
        .links(&[("isp", "router"), ("router", "pc")]);
    let home = analyze_health(&home.0);
    assert_eq!(names_of(&home), ["router"]);
    assert!(home.score < 80, "{}", home.score);
}

fn names_of(report: &HealthReport) -> Vec<String> {
    names(&report.single_points).into_iter().map(|n| n.to_string()).collect()
}

/// Two providers, each behind its own firewall: losing a firewall leaves only its own
/// provider alone, and nobody needs that one any more.
#[test]
fn the_score_goes_by_who_loses_the_way_out() {
    use DeviceType::*;
    let design = Design::new()
        .device(Isp, "isp-1", |_| {})
        .device(Isp, "isp-2", |_| {})
        .device(Firewall, "fw-1", |_| {})
        .device(Firewall, "fw-2", |_| {})
        .device(Server, "server", |_| {})
        .links(&[("isp-1", "fw-1"), ("isp-2", "fw-2"), ("fw-1", "server"), ("fw-2", "server")]);
    let report = analyze_health(&design.0);
    assert_eq!((report.single_points.len(), report.score), (0, 100));
    // With the internet drawn, a router before the firewall is needed as well.
    let chain = Design::new()
        .device(Isp, "isp", |_| {})
        .device(Router, "router", |_| {})
        .device(Firewall, "fw", |_| {})
        .device(Server, "server", |_| {})
        .links(&[("isp", "router"), ("router", "fw"), ("fw", "server")]);
    assert_eq!(names_of(&analyze_health(&chain.0)), ["router", "fw"]);
    // A provider is outside the design, and a carrier's cloud is the way out when no internet is drawn.
    let sites = Design::new()
        .device(Cloud, "carrier", |_| {})
        .device(Router, "north", |_| {})
        .device(Router, "south", |_| {})
        .device(Router, "core", |_| {})
        .links(&[("core", "carrier"), ("north", "core"), ("south", "core")]);
    assert_eq!(names_of(&analyze_health(&sites.0)), ["core"]);
}

#[test]
fn without_a_way_out_the_larger_part_is_what_is_left() {
    let design =
        Design::switches(&["a", "b", "c", "d", "e"]).links(&[("a", "b"), ("b", "c"), ("c", "d"), ("d", "e")]);
    let points: Vec<_> =
        single_points(&design.0).into_iter().map(|p| (p.device.to_string(), p.isolates)).collect();
    assert_eq!(points, [("c".to_owned(), 2), ("b".to_owned(), 1), ("d".to_owned(), 1)]);
}

/// An id is made at random, so the same drawing listed them in another order each time.
#[test]
fn single_points_alike_go_by_their_names() {
    let row = ["SW-2", "SW-10", "SW-9", "SW-1"];
    for turn in 0..row.len() {
        let mut design = Design::new().device(DeviceType::Isp, "isp", |_| {});
        for (i, name) in row.iter().enumerate() {
            let id = format!("id-{}", (i + turn) % row.len());
            design = design.device(DeviceType::Switch, &id, |d| d.name = (*name).into());
            design = design.device(DeviceType::Server, &format!("on-{id}"), |_| {});
            design = design.links(&[("isp", &id), (&id, &format!("on-{id}"))]);
        }
        let report = analyze_health(&design.0);
        let name = |id: &Id| design.0.devices.get(id.as_str()).unwrap().name.clone();
        let names: Vec<_> = report.single_points.iter().map(name).collect();
        assert_eq!(names, ["SW-1", "SW-2", "SW-9", "SW-10"], "turn {turn}");
    }
}

#[test]
fn only_members_of_one_port_channel_can_conflict() {
    let conflicts = |edits: [fn(&mut nexmap_model::Link); 2]| {
        let design =
            Design::switches(&["a", "b"]).link_with("a", "b", edits[0]).link_with("b", "a", edits[1]);
        analyze_health(&design.0).conflicting_links.len()
    };
    assert_eq!(
        conflicts([
            |l| (l.vlan, l.lacp) = (Some("10".into()), Some("Po1".into())),
            |l| (l.vlan, l.lacp) = (Some("20".into()), Some("po1 ".into())),
        ]),
        2
    );
    assert_eq!(
        conflicts([
            |l| (l.mode, l.lacp) = (Some(LinkMode::Access), Some("Po1".into())),
            |l| (l.mode, l.lacp) = (Some(LinkMode::Trunk), Some("Po1".into())),
        ]),
        2
    );
    assert_eq!(
        conflicts([
            |l| (l.vlan, l.lacp) = (Some("10, 20".into()), Some("Po1".into())),
            |l| (l.vlan, l.lacp) = (Some("10,20".into()), Some("Po1".into())),
        ]),
        0
    );
    // A VLAN per link between a firewall and a switch is a design, not a mistake.
    assert_eq!(conflicts([|l| l.vlan = Some("10".into()), |l| l.vlan = Some("20".into())]), 0);
}

#[test]
fn guessed_links_come_with_a_caveat() {
    let design = Design::switches(&["a", "b"]).link_with("a", "b", |l| l.inferred = Some(true));
    let report = analyze_health(&design.0);
    assert!(report.scan_derived);
    assert_eq!((report.issues[0].code, names(&report.issues[0].objects)), (Code::ScanDerived, vec!["a-b"]));
}

#[test]
fn independent_paths_are_counted() {
    let chain = Design::switches(&["a", "b", "c", "d"]).links(&[("a", "b"), ("b", "c")]);
    assert_eq!(redundancy(&chain, "a", "c"), (1, vec!["a-b".into(), "b-c".into()]));
    assert_eq!(redundancy(&chain, "a", "d"), (0, vec![]));
    assert_eq!(redundancy(&chain, "a", "a"), (0, vec![]));
    assert_eq!(redundancy(&chain, "a", "gone"), (0, vec![]));
    let ring = chain.links(&[("c", "d"), ("d", "a")]);
    assert_eq!(redundancy(&ring, "a", "c"), (2, vec![]));
    let doubled = Design::switches(&["a", "b"]).links(&[("a", "b"), ("a", "b")]);
    assert_eq!(redundancy(&doubled, "a", "b"), (2, vec![]));
}

#[test]
fn a_later_path_may_take_back_a_link_of_an_earlier_one() {
    // The shortest way a-b-c-z uses the link both others need to swap over.
    let design = Design::switches(&["a", "b", "c", "d", "e", "f", "g", "z"]).links(&[
        ("a", "b"),
        ("b", "c"),
        ("c", "z"),
        ("a", "d"),
        ("d", "e"),
        ("e", "c"),
        ("b", "f"),
        ("f", "g"),
        ("g", "z"),
    ]);
    assert_eq!(redundancy(&design, "a", "z").0, 2);
}

#[test]
fn only_links_that_separate_the_two_are_critical() {
    let design = Design::switches(&["a", "b", "c", "x", "y", "p", "q"]).links(&[
        ("a", "b"),
        ("b", "c"),
        ("b", "x"),
        ("x", "y"),
        ("c", "p"),
        ("p", "q"),
        ("q", "c"),
    ]);
    assert_eq!(redundancy(&design, "a", "q"), (1, vec!["a-b".into(), "b-c".into()]));
    let doubled = design.link("a", "b");
    assert_eq!(redundancy(&doubled, "a", "q"), (1, vec!["b-c".into()]));
}

/// The definition, the slow way: remove each device and see who loses the exits, or
/// in a design without any, who is outside the largest piece left.
#[test]
fn single_points_match_failing_each_device_in_turn() {
    use DeviceType::*;
    let mut seed = 7u32;
    let mut random = |below: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 12) as usize % below
    };
    for round in 0..300 {
        let count = 2 + random(14);
        let ids: Vec<String> = (0..count).map(|i| format!("d{i:02}")).collect();
        let mut design = Design::new();
        for id in &ids {
            let kinds =
                [Switch, Switch, Server, Router, Firewall, Isp, Camera, AccessPoint, ManagedDb, NatGateway];
            let alike = [Switch, Switch, Server, CloudSubnet];
            let kind = if round % 4 == 0 { alike[random(4)].clone() } else { kinds[random(10)].clone() };
            design = design.device(kind, id, |_| {});
        }
        for _ in 0..random(count * 2) {
            design = design.link(&ids[random(count)], &ids[random(count)]);
        }

        let graph = Graph::new(&design.0);
        let exits = exits(graph.devices(), graph.all_edges());
        let parts = graph.components();
        // What stands at a provider is joined like all else, and is never counted.
        let ours: Vec<bool> = graph.devices().iter().map(|d| !is_at_provider(&d.device_type)).collect();
        let reached = |failed: Option<usize>| {
            let mut seen = vec![false; count];
            let mut stack: Vec<usize> = exits.iter().copied().filter(|e| Some(*e) != failed).collect();
            while let Some(device) = stack.pop() {
                if !std::mem::replace(&mut seen[device], true) {
                    stack.extend(graph.neighbours(device).into_iter().filter(|n| Some(*n) != failed));
                }
            }
            seen
        };
        let before = reached(None);
        let outside_largest = |failed: usize| {
            let mut seen = vec![false; count];
            seen[failed] = true;
            let mut pieces = Vec::new();
            for start in (0..count).filter(|&i| parts[i] == parts[failed]) {
                let (mut stack, mut size) = (vec![start], 0usize);
                while let Some(device) = stack.pop() {
                    if !std::mem::replace(&mut seen[device], true) {
                        size += usize::from(ours[device]);
                        stack.extend(graph.neighbours(device));
                    }
                }
                pieces.push(size);
            }
            let all = parts.iter().filter(|part| **part == parts[failed]).count() - 1;
            match pieces.iter().max().copied().unwrap_or(0) {
                1 if all > 1 => pieces.iter().sum::<usize>(),
                most if most * 2 < pieces.iter().sum() => pieces.iter().sum::<usize>(),
                most => pieces.iter().sum::<usize>() - most,
            }
        };
        let mut want: Vec<_> = (0..count)
            .map(|failed| {
                let after = reached(Some(failed));
                let isolates = if !exits.is_empty() {
                    (0..count).filter(|&i| i != failed && ours[i] && before[i] && !after[i]).count()
                } else {
                    outside_largest(failed)
                };
                // Without a way out it is told by the size of the pieces, and not here.
                let is_theirs = |&i: &usize| i != failed && !ours[i] && before[i] && !after[i];
                let theirs = if exits.is_empty() { 0 } else { (0..count).filter(is_theirs).count() };
                SinglePoint { device: ids[failed].as_str().into(), isolates, theirs }
            })
            .filter(|point| {
                let kind = &design.0.devices.get(point.device.as_str()).unwrap().device_type;
                point.isolates > 0 && !is_outside(kind)
            })
            .collect();
        let name = |id: &Id| display_name(design.0.devices.get(id.as_str()).unwrap()).to_owned();
        want.sort_by_key(|p| {
            (std::cmp::Reverse(p.isolates), name(&p.device).chars().count(), name(&p.device))
        });
        let mut got = single_points(&design.0);
        if exits.is_empty() {
            got.iter_mut().for_each(|p| p.theirs = 0);
        }
        assert_eq!(got, want, "round {round}");
    }
}

/// Behind a firewall it is one of those that lose the way out. On its own it is the way in.
#[test]
fn a_load_balancer_is_a_way_out_only_where_there_is_no_other() {
    use DeviceType::*;
    let ways = |design: &Design| -> Vec<String> {
        let graph = Graph::new(&design.0);
        let devices = graph.devices();
        exits(devices, graph.all_edges()).into_iter().map(|i| devices[i].id.to_string()).collect()
    };
    let alone = Design::new()
        .device(LoadBalancer, "lb", |_| {})
        .device(Server, "web-1", |_| {})
        .device(Server, "web-2", |_| {})
        .links(&[("lb", "web-1"), ("lb", "web-2")]);
    assert_eq!(ways(&alone), ["lb"]);
    let behind = alone.device(Firewall, "fw", |_| {}).link("fw", "lb");
    assert_eq!(ways(&behind), ["fw"]);
    let points = single_points(&behind.0);
    assert_eq!((points[0].device.as_str(), points[0].isolates), ("fw", 3));
    assert_eq!((points[1].device.as_str(), points[1].isolates), ("lb", 2));
}

/// The number goes by the drawing, so it says so where the racks join more than that.
#[test]
fn a_cable_that_is_only_in_the_racks_is_not_counted_and_that_is_said() {
    let ports = |d: &mut Device| d.interfaces = vec![crate::testing::port("1", None)];
    let chain = |design: Design| design.links(&[("a", "b"), ("b", "c")]);
    let new = || ["a", "b", "c"].iter().fold(Design::new(), |d, id| d.device(DeviceType::Switch, id, ports));
    let said = |design: Design| analyze_health(&design.0).issues[0].message.clone();
    let plain = "b is a single point of failure. Losing it cuts off 2 devices";
    assert_eq!(said(chain(new().cable(("a", "1"), ("b", "1")))), format!("{plain}."));
    let more = said(chain(new().cable(("a", "1"), ("c", "1"))));
    assert_eq!(more, format!("{plain}, as drawn on the diagram."));
}

/// A desk is linked to its port on the panel, and from there a cable in the rack goes to the switch.
#[test]
fn a_cable_from_a_panel_that_a_desk_is_linked_to_is_more_than_the_drawing() {
    let ports = |d: &mut Device| d.interfaces = vec![crate::testing::port("1", None)];
    let design = |cabled: bool, drawn: bool| {
        let mut all =
            ["a", "b", "c"].iter().fold(Design::new(), |d, id| d.device(DeviceType::Switch, id, ports));
        all = all.device(DeviceType::PatchPanel, "panel", ports).device(DeviceType::EndUser, "desk", |_| {});
        all = all.links(&[("a", "b"), ("b", "c")]);
        all = all.link_with("panel", "desk", |l| l.source_iface_id = Some("1".into()));
        all = if cabled { all.cable(("c", "1"), ("panel", "1")) } else { all };
        if drawn { all.link("c", "panel") } else { all }
    };
    let said = |design: Design| {
        let report = analyze_health(&design.0);
        let about = |i: &&Issue| i.message.starts_with("b is a single point of failure.");
        report.issues.iter().find(about).unwrap().message.clone()
    };
    let plain = "b is a single point of failure. Losing it cuts off 2 devices";
    assert_eq!(said(design(false, false)), format!("{plain}."));
    assert_eq!(said(design(true, false)), format!("{plain}, as drawn on the diagram."));
    // Where the drawing leads there itself, nothing is missing on it.
    assert!(!said(design(true, true)).contains("as drawn"));
}
