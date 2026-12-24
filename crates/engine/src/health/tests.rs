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
    assert_eq!((report.score, report.segments), (92, 1));
    assert_eq!(report.issues[0].message, "b is a single point of failure. Losing it splits the network.");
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

/// The definition, the slow way: remove each device and see who loses the exits.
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
            let kinds = [Switch, Switch, Server, Router, Firewall, Isp, Camera, AccessPoint];
            let kind = if round % 4 == 0 { Switch } else { kinds[random(8)].clone() };
            design = design.device(kind, id, |_| {});
        }
        for _ in 0..random(count * 2) {
            design = design.link(&ids[random(count)], &ids[random(count)]);
        }

        let graph = Graph::new(&design.0);
        let exits = exits(&graph, graph.all_edges());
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
        let mut want: Vec<_> = (0..count)
            .map(|failed| {
                let after = reached(Some(failed));
                let isolates = (0..count).filter(|&i| i != failed && before[i] && !after[i]).count();
                SinglePoint { device: ids[failed].as_str().into(), isolates }
            })
            .filter(|point| point.isolates > 0)
            .collect();
        want.sort_by(|a, b| b.isolates.cmp(&a.isolates).then_with(|| a.device.cmp(&b.device)));
        assert_eq!(single_points(&design.0), want, "round {round}");
    }
}
