use nexmap_model::*;

use super::*;
use crate::testing::{Design, names, port, role};

fn connect(from: &str, to: &str, minimum: usize) -> CustomRule {
    make_rule(RuleKind::Connectivity, from, to, minimum)
}

fn isolate(from: &str, to: &str) -> CustomRule {
    make_rule(RuleKind::Isolation, from, to, 0)
}

fn place(role: &str, target: &str) -> CustomRule {
    make_rule(RuleKind::Placement, role, target, 0)
}

fn broken(design: &Design, rule: &CustomRule) -> Vec<String> {
    evaluate_rule(&design.0, rule).map(|v| v.objects.iter().map(Id::to_string).collect()).unwrap_or_default()
}

/// Declares the rule and explains what breaks it.
fn reasons(design: Design, rule: CustomRule) -> Vec<String> {
    let mut document = design.0;
    document.custom_rules.insert(rule);
    let violations = evaluate(&document);
    violations.iter().flat_map(|v| explain(&document, v)).map(|o| o.reason).collect()
}

fn address(role: &str, ip: &str) -> impl FnOnce(&mut Device) {
    let (role, ip) = (role.to_owned(), ip.to_owned());
    |d| (d.role, d.management_ip) = (Some(role), Some(ip))
}

fn vlan(id: i64) -> impl FnOnce(&mut Subnet) {
    move |s| s.vlan_id = Some(id)
}

#[test]
fn only_declared_built_in_rules_are_checked() {
    let mut document = Design::new()
        .device(DeviceType::Switch, "s", |d| d.name = " ".into())
        .device(DeviceType::Isp, "isp", |_| {})
        .subnet("10.0.0.0/24", "lan", |_| {})
        .0;
    assert_eq!(evaluate(&document), []);
    document.invariants = BuiltIn::ALL.iter().rev().map(|r| r.id().into()).chain(["future".into()]).collect();
    let violations = evaluate(&document);
    let told: Vec<_> = violations.iter().map(|v| (v.rule.as_str(), names(&v.objects), v.todo())).collect();
    assert_eq!(
        told,
        [
            ("every-device-addressed", vec!["s"], "1 to fix".to_owned()),
            ("every-device-named", vec!["s"], "1 to fix".to_owned()),
            ("every-subnet-has-gateway", vec!["lan"], "1 to fix".to_owned()),
        ]
    );
    let offender = &explain(&document, &violations[1])[0];
    assert_eq!((offender.name.as_str(), offender.reason.as_str()), ("Switch", "no name"));
}

#[test]
fn a_hub_is_a_single_point_of_failure_and_twin_hubs_are_not() {
    let mut star = Design::switches(&["a", "b", "hub"]).links(&[("a", "hub"), ("b", "hub")]).0;
    star.invariants = vec![BuiltIn::NoSinglePointOfFailure.id().into()];
    let violations = evaluate(&star);
    assert_eq!(names(&violations[0].objects), ["hub"]);
    assert_eq!(explain(&star, &violations[0])[0].reason, "its failure cuts off 2 devices");

    let links = [("a", "h1"), ("a", "h2"), ("b", "h1"), ("b", "h2")];
    let mut twin = Design::switches(&["a", "b", "h1", "h2"]).links(&links).0;
    twin.invariants = star.invariants;
    assert_eq!(evaluate(&twin), []);
}

#[test]
fn connectivity_counts_different_neighbours_of_the_role() {
    let design = Design::new()
        .device(DeviceType::Switch, "acc", role(" Access"))
        .device(DeviceType::Switch, "c1", role("core"))
        .device(DeviceType::Switch, "c2", role("CORE"))
        .links(&[("acc", "c1"), ("acc", "c1")]);
    let rule = connect("access", "core", 2);
    assert_eq!(rule_label(&rule), "Every “access” connects to at least 2 “core”");
    assert_eq!(broken(&design, &rule), ["acc"]);
    let design = design.link("c2", "acc");
    assert_eq!(broken(&design, &rule), Vec::<String>::new());
    assert_eq!(reasons(design, connect("access", "core", 3)), ["links to 2 “core”, not 3"]);
}

#[test]
fn isolation_means_no_path_at_all_and_names_the_way_through() {
    let design = |links| {
        Design::new()
            .device(DeviceType::Laptop, "g", role("guest"))
            .device(DeviceType::Server, "srv", role("internal"))
            .device(DeviceType::Switch, "sw", role("core"))
            .links(links)
    };
    let rule = isolate("guest", "internal");
    assert_eq!(broken(&design(&[("g", "sw")]), &rule), Vec::<String>::new());
    let joined = &[("g", "sw"), ("sw", "srv")];
    assert_eq!(broken(&design(joined), &rule), ["g"]);
    assert_eq!(reasons(design(joined), rule), ["reaches “internal” srv through sw"]);
    assert_eq!(reasons(design(joined), isolate("guest", "core")), ["reaches “core” sw directly"]);
    // "No core may reach a core" is not broken by one core reaching itself.
    assert_eq!(broken(&design(joined), &isolate("core", "core")), Vec::<String>::new());
}

#[test]
fn placement_goes_by_subnet_name_range_or_vlan() {
    let design = || {
        Design::new()
            .device(DeviceType::Camera, "in", address("Camera", "10.20.0.7/24"))
            .device(DeviceType::Camera, "out", address("camera", "10.10.0.5"))
            .device(DeviceType::Camera, "lost", address("camera", "192.168.1.5"))
            .device(DeviceType::Camera, "bare", address("camera", ""))
            .device(DeviceType::PatchPanel, "panel", role("camera"))
            .subnet("10.20.0.0/24", "CCTV", vlan(20))
            .subnet("10.21.0.0/24", "CCTV-B", vlan(20))
            .subnet("10.10.0.0/24", "Office", vlan(10))
    };
    for target in ["cctv", " 10.20.0.0/24 ", "VLAN 20", "vlan-20"] {
        assert_eq!(broken(&design(), &place("camera", target)), ["out", "lost", "bare"], "{target}");
    }
    assert_eq!(broken(&design(), &place("camera", "Ghost")).len(), 4);
    assert_eq!(
        reasons(design(), place("camera", "CCTV")),
        [
            "10.10.0.5 is in “Office”, not “CCTV”",
            "192.168.1.5 is in no subnet, not “CCTV”",
            "no management address"
        ]
    );
    assert_eq!(
        reasons(design(), place("camera", "VLAN 20"))[0],
        "10.10.0.5 is in “Office” (VLAN 10), not VLAN 20"
    );
    assert_eq!(reasons(design(), place("camera", "Ghost"))[0], "no subnet is named “Ghost”");
    assert_eq!(reasons(design(), place("camera", "VLAN 30"))[0], "no subnet is on VLAN 30");
    let rule = place("camera", "vlan20");
    assert_eq!(
        (rule.subnet.as_deref(), rule_label(&rule).as_str()),
        (Some("VLAN 20"), "Every “camera” is on VLAN 20")
    );
}

#[test]
fn a_vlan_rule_also_reads_the_switch_port() {
    let patched = |vlan_id, ip: &str| {
        Design::new()
            .device(DeviceType::Switch, "SW1", |d| d.interfaces = vec![port("Gi0/3", Some(vlan_id))])
            .device(DeviceType::Camera, "cam", address("camera", ip))
            .subnet("10.20.0.0/24", "CCTV", vlan(20))
            .cable(("SW1", "Gi0/3"), ("cam", "eth0"))
    };
    assert_eq!(broken(&patched(20, "10.20.0.10"), &place("camera", "VLAN 20")), Vec::<String>::new());
    assert_eq!(reasons(patched(10, "10.20.0.10"), place("camera", "VLAN 20")), ["SW1 Gi0/3 is on VLAN 10"]);
    assert_eq!(
        reasons(patched(10, "10.10.0.5"), place("camera", "VLAN 20")),
        ["10.10.0.5 is in no subnet, not VLAN 20; SW1 Gi0/3 is on VLAN 10"]
    );
    assert_eq!(broken(&patched(10, "10.20.0.10"), &place("camera", "CCTV")), Vec::<String>::new());
}

#[test]
fn a_count_is_broken_by_absence() {
    let design = Design::new().device(DeviceType::Firewall, "fw", role("edge")).device(
        DeviceType::Switch,
        "s",
        role("Firewall"),
    );
    let rule = make_rule(RuleKind::Count, "firewall", "", 3);
    let violation = evaluate_rule(&design.0, &rule).unwrap();
    assert_eq!(
        (violation.objects.len(), violation.shortfall, violation.todo().as_str()),
        (0, Some(1), "1 short")
    );
    assert_eq!(violation.label, "At least 3 “firewall”");
    assert_eq!(evaluate_rule(&design.0, &make_rule(RuleKind::Count, "firewall", "", 2)), None);
}

#[test]
fn a_device_without_a_role_goes_by_its_type() {
    let design = Design::new()
        .device(DeviceType::Switch, "sw", |_| {})
        .device(DeviceType::Switch, "core", role("core"))
        .device(DeviceType::Router, "r", |_| {});
    assert_eq!(broken(&design, &connect("switch", "router", 1)), ["sw"]);
}

#[test]
fn half_written_and_unknown_rules_are_not_checked() {
    let design = Design::switches(&["a", "b"]).link("a", "b");
    let unknown = CustomRule { kind: RuleKind::Other("capacity".into()), ..connect("switch", "router", 2) };
    let no_minimum = CustomRule { min: f64::NAN, ..connect("switch", "router", 2) };
    for rule in [unknown, no_minimum, connect("switch", " ", 2), isolate("", "b"), place("switch", " ")] {
        assert!(!is_checkable(&rule));
        assert_eq!(evaluate_rule(&design.0, &rule), None);
    }
    assert_eq!(make_rule(RuleKind::Count, "x", "", 20_000).min, 500.);
}

#[test]
fn name_templates_are_exact_apart_from_their_wildcards() {
    let fits = |template: &str, name: &str| NameTemplate::new(template).unwrap().matches(name);
    assert!(["FW-1", "FW-12", " FW-3 "].iter().all(|n| fits("FW-#", n)));
    assert!(!["FW-", "fw-1", "FW-1a", "XFW-1", "FW-x", ""].iter().any(|n| fits("FW-#", n)));
    assert!(fits("SW.*-#", "SW.core-3") && fits("*-*", "a-b-c"));
    assert!(!fits("SW.#", "SWx1") && !fits("##", "7"));
    assert_eq!(NameTemplate::new("  "), None);
    let made = |template: &str| NameTemplate::new(template).unwrap().generate(7);
    assert_eq!(
        (made("FW-#"), made("FW-#-#"), made("*-#"), made("Edge")),
        (Some("FW-7".into()), None, None, None)
    );
}

#[test]
fn a_hostile_template_cannot_stall_a_check() {
    let start = std::time::Instant::now();
    let fits = |template: &str, name: &str| NameTemplate::new(template).unwrap().matches(name);
    assert!(!fits(&("*".repeat(40) + "X"), &"a".repeat(400)));
    assert!(!fits(&"a".repeat(1_000_000), "a"));
    assert!(!fits("*#", &"a".repeat(1_000_000)));
    assert!(fits(&"*".repeat(256), &"a".repeat(4096)));
    assert!(start.elapsed().as_secs() < 5);
}

#[test]
fn naming_rules_explain_each_name() {
    let design = Design::new()
        .device(DeviceType::Firewall, "FW-1", |_| {})
        .device(DeviceType::Firewall, "Firewall 2", role("edge"))
        .device(DeviceType::Firewall, "", |_| {});
    let rule = make_rule(RuleKind::Naming, "firewall", " FW-# ", 0);
    assert_eq!(rule_label(&rule), "Every “firewall” is named like “FW-#”");
    assert_eq!(reasons(design, rule), ["“Firewall 2” does not match “FW-#”", "no name, not “FW-#”"]);
}

#[test]
fn saying_a_rule_again_finds_the_first_one() {
    let mut document = Document::new("x");
    document.custom_rules.extend([
        make_rule(RuleKind::Count, "Firewall", "", 2),
        make_rule(RuleKind::Naming, "firewall", "FW-#", 0),
    ]);
    let found = |rule| find_restated(&document, &rule).map(|r| r.min);
    assert_eq!(found(make_rule(RuleKind::Count, "firewall ", "", 3)), Some(2.));
    assert_eq!(found(make_rule(RuleKind::Naming, "firewall", "FW-#", 0)), Some(0.));
    assert_eq!(found(make_rule(RuleKind::Naming, "firewall", "fw-#", 0)), None);
}

/// Two firewalls, and an enforced rule to keep at least two.
fn guarded() -> Editor {
    let mut document =
        Design::new().device(DeviceType::Firewall, "a", |_| {}).device(DeviceType::Firewall, "b", |_| {}).0;
    document
        .custom_rules
        .insert(CustomRule { id: "two".into(), ..make_rule(RuleKind::Count, "firewall", "", 2) });
    document.enforced_rules = Some(vec!["two".into()]);
    Editor::new(document)
}

fn delete(id: &'static str) -> impl FnOnce(&mut Document) {
    move |d| d.remove_devices(&[id.into()].into())
}

#[test]
fn an_enforced_rule_refuses_the_edit_that_breaks_it() {
    let mut editor = guarded();
    let blocked = editor.try_edit("Delete", delete("b"), check_enforced).unwrap_err();
    assert_eq!(
        blocked.to_string(),
        "This change would break At least 2 “firewall”, which is enforced. Stop enforcing it in the Rules tab to make this change."
    );
    assert_eq!((editor.document().devices.len(), editor.undo_label()), (2, None));
    let renamed = editor.try_edit(
        "Rename",
        |d| {
            d.devices.update("a", |x| x.name = "new".into());
        },
        check_enforced,
    );
    assert_eq!(renamed, Ok(true));
}

#[test]
fn changing_the_rules_or_repairing_a_broken_one_is_never_refused() {
    let raise = |d: &mut Document| {
        d.custom_rules.update("two", |r| r.min = 5.);
    };
    let mut editor = guarded();
    assert_eq!(editor.try_edit("Raise", raise, check_enforced), Ok(true));
    // Already broken, so further edits are free.
    assert_eq!(editor.try_edit("Delete", delete("b"), check_enforced), Ok(true));

    let mut editor = guarded();
    let release = |d: &mut Document| {
        d.enforced_rules = None;
        delete("b")(d);
    };
    assert_eq!(editor.try_edit("Release", release, check_enforced), Ok(true));
}

#[test]
fn a_built_in_rule_is_enforced_only_while_declared() {
    let mut document = Design::switches(&["a"]).0;
    document.enforced_rules = Some(vec![BuiltIn::EveryDeviceNamed.id().into()]);
    let blank = |d: &mut Document| {
        d.devices.update("a", |x| x.name.clear());
    };
    assert_eq!(Editor::new(document.clone()).try_edit("Blank", blank, check_enforced), Ok(true));
    document.invariants = vec![BuiltIn::EveryDeviceNamed.id().into()];
    assert!(Editor::new(document).try_edit("Blank", blank, check_enforced).is_err());
}

/// Reads a sentence against a design with a few roles, as kind, role, target and
/// minimum.
fn read(sentence: &str) -> Option<(String, String, String, f64)> {
    let design = ["camera", "access", "core", "guest", "internal", "Core Network"]
        .iter()
        .fold(Design::new(), |design, name| design.device(DeviceType::Switch, name, role(name)))
        .subnet("10.10.0.0/24", "CCTV", |_| {});
    let rule = parse_rule(&design.0, sentence)?;
    let target = rule.subnet.or(rule.pattern).unwrap_or(rule.to_role);
    Some((rule.kind.to_string(), rule.from_role, target, rule.min))
}

#[test]
fn rules_are_read_the_way_people_say_them() {
    type Reading = (&'static str, &'static str, &'static str, f64);
    let cases: &[(&[&str], Reading)] = &[
        (
            &[
                "every access connects to 2 core",
                "Every access connects to at least 2 core",
                "each access connects to ≥2 core",
                "all access links to >= 2 core.",
                "every access uplinks to 2 cores",
            ],
            ("connectivity", "access", "core", 2.),
        ),
        (&["every switch connects to at least 2 routers"], ("connectivity", "switch", "router", 2.)),
        (
            &[
                "no guest may reach internal",
                "No guests can reach internal",
                "guest must not reach internal",
                "guest devices must not reach internal",
                "guests cannot reach internal",
                "guest can't reach internal",
                "guest can’t reach internal",
                "isolate guest from internal",
            ],
            ("isolation", "guest", "internal", 0.),
        ),
        (&["no guest may reach \"core network\""], ("isolation", "guest", "Core Network", 0.)),
        (
            &[
                "every camera lives in CCTV",
                "all cameras live in subnet cctv",
                "each camera is in the CCTV subnet",
                "every camera in CCTV",
            ],
            ("placement", "camera", "CCTV", 0.),
        ),
        (&["every camera in 10.20.0.0/24"], ("placement", "camera", "10.20.0.0/24", 0.)),
        (&["every camera belongs in \"Camera VLAN\""], ("placement", "camera", "Camera VLAN", 0.)),
        (
            &[
                "every camera is on VLAN 20",
                "all cameras are on vlan20",
                "cameras on vlan 20",
                "each camera lives in VLAN-20",
                "every camera in the vlan 20",
            ],
            ("placement", "camera", "VLAN 20", 0.),
        ),
        (
            &["at least 2 core", "need at least 2 cores", "there exist at least 2 core"],
            ("count", "core", "", 2.),
        ),
        (
            &["There must be ≥2 firewalls.", "we need at least 2 firewall devices"],
            ("count", "firewall", "", 2.),
        ),
        (&[">= 2 \"Core Network\""], ("count", "Core Network", "", 2.)),
        (&["at least 4 widgets"], ("count", "widgets", "", 4.)),
        (
            &[
                "every firewall is named FW-#",
                "all firewalls are named like FW-#",
                "firewalls named FW-#",
                "name every firewall FW-#",
            ],
            ("naming", "firewall", "FW-#", 0.),
        ),
        (&["every core is named \"Core #\""], ("naming", "core", "Core #", 0.)),
    ];
    for (sentences, (kind, role, target, minimum)) in cases {
        for sentence in *sentences {
            let want = Some(((*kind).to_owned(), (*role).to_owned(), (*target).to_owned(), *minimum));
            assert_eq!(read(sentence), want, "{sentence}");
        }
    }
}

#[test]
fn anything_else_is_not_a_rule() {
    for sentence in [
        "",
        "\"",
        "restore",
        "add router",
        "every",
        "every camera",
        "no single point of failure",
        "at least core",
        "at least 0 core",
        "at least 501 core",
        "at least 99999999999999999999999 core",
        "at least 2 core switches",
        "every access connects to 0 core",
        "every camera on vlan 5000",
        "every camera on vlan 0",
        "every camera in vlan5000",
        "every \"\" lives in CCTV",
    ] {
        assert_eq!(read(sentence), None, "{sentence}");
    }
}

/// Two firewalls, two cores, two dual-homed access switches, cameras in CCTV,
/// and a kiosk on its own.
fn campus() -> Design {
    let at = |ip: &str| {
        let ip = ip.to_owned();
        |d: &mut Device| d.management_ip = Some(ip)
    };
    Design::new()
        .device(DeviceType::Firewall, "FW1", at("10.0.0.1"))
        .device(DeviceType::Firewall, "FW2", at("10.0.0.2"))
        .device(DeviceType::Switch, "C1", address("core", "10.0.0.3"))
        .device(DeviceType::Switch, "C2", address("core", "10.0.0.4"))
        .device(DeviceType::Switch, "A1", address("access", "10.0.0.5"))
        .device(DeviceType::Switch, "A2", address("access", "10.0.0.6"))
        .device(DeviceType::Camera, "Cam1", address("camera", "10.20.0.10"))
        .device(DeviceType::Camera, "Cam2", address("camera", "10.20.0.11"))
        .device(DeviceType::EndUser, "Kiosk", address("guest", "192.168.9.9"))
        .links(&[
            ("FW1", "C1"),
            ("FW1", "C2"),
            ("FW2", "C1"),
            ("FW2", "C2"),
            ("A1", "C1"),
            ("A1", "C2"),
            ("A2", "C1"),
            ("A2", "C2"),
            ("Cam1", "A1"),
            ("Cam2", "A2"),
        ])
        .subnet("10.20.0.0/24", "CCTV", |s| s.gateway = Some("10.20.0.1".into()))
}

fn suggested(document: &Document) -> Vec<String> {
    suggest_rules(document).into_iter().map(|s| s.label).collect()
}

#[test]
fn suggestions_lock_in_what_the_design_already_does() {
    let labels = suggested(&campus().0);
    assert_eq!(labels[0], "At least 2 “firewall”");
    for want in [
        "At least 2 “core”",
        "Every “access” connects to at least 2 “core”",
        "Every “camera” lives in “CCTV”",
        "No “guest” may reach “access”",
    ] {
        assert!(labels.iter().any(|l| l == want), "{want} not in {labels:?}");
    }
    assert!(!labels.contains(&"At least 2 “camera”".into()));
    assert!(labels.len() <= 8);
}

#[test]
fn a_suggestion_holds_now_and_goes_away_once_declared() {
    let mut document = campus().0;
    let first = suggest_rules(&document);
    for suggestion in &first {
        match &suggestion.rule {
            Suggested::BuiltIn(rule) => document.invariants.push(rule.id().into()),
            Suggested::Custom(rule) => drop(document.custom_rules.insert((**rule).clone())),
        }
    }
    assert_eq!(evaluate(&document), []);
    let second = suggested(&document);
    assert!(first.iter().all(|s| !second.contains(&s.label)), "{second:?}");
}

#[test]
fn broken_patterns_are_not_suggested() {
    let mut document = campus().0;
    document.links.remove("A1-C2");
    let labels = suggested(&document);
    assert!(!labels.contains(&"Every “access” connects to at least 2 “core”".into()));
    assert!(labels.contains(&"Every “access” connects to at least 1 “core”".into()));
}

#[test]
fn a_shared_vlan_and_a_shared_name_pattern_are_noticed() {
    let design = Design::new()
        .device(DeviceType::Camera, "x", address("camera", "10.20.0.10"))
        .device(DeviceType::Camera, "y", address("camera", "10.21.0.10"))
        .device(DeviceType::Firewall, "FW-1", |_| {})
        .device(DeviceType::Firewall, "FW-12", |_| {})
        .subnet("10.20.0.0/24", "A", vlan(20))
        .subnet("10.21.0.0/24", "B", vlan(20));
    let labels = suggested(&design.0);
    assert!(labels.contains(&"Every “camera” is on VLAN 20".into()), "{labels:?}");
    assert!(labels.contains(&"Every “firewall” is named like “FW-#”".into()), "{labels:?}");
}

#[test]
fn a_small_or_unwired_design_gets_no_empty_suggestions() {
    assert_eq!(suggested(&Design::switches(&["a"]).0), Vec::<String>::new());
    let apart = Design::new().device(DeviceType::Laptop, "g", role("guest")).device(
        DeviceType::Server,
        "db",
        role("internal"),
    );
    let labels = suggested(&apart.0);
    assert!(!labels.iter().any(|l| l.contains("reach") || l.contains("gateway")), "{labels:?}");
}

/// Why a rule finds nothing to check, if so.
fn nothing(design: &Design, rule: &CustomRule) -> Option<String> {
    let mut document = design.0.clone();
    document.custom_rules.insert(rule.clone());
    let found = unmatched(&document);
    assert_eq!(all_checked(&document, &found), found.is_empty());
    found.into_iter().next().map(|u| u.why)
}

#[test]
fn a_rule_that_finds_nothing_to_check_is_not_kept() {
    let design = Design::new()
        .device(DeviceType::Server, "nvr", |d| d.role = Some("Recording".into()))
        .device(DeviceType::Switch, "sw", |_| {})
        .device(DeviceType::PatchPanel, "pp", |_| {})
        .subnet("10.0.0.0/24", "Doors", |_| {});
    let role =
        Some("A device with a role goes by its role, and no longer by its type: nvr is “Recording”.".into());
    let no = |what: &str| Some(format!("This design has no “{what}”."));
    // The type counts only without a role.
    assert_eq!(nothing(&design, &place("server", "Doors")), role);
    assert_eq!(nothing(&design, &connect("server", "switch", 1)), role);
    assert_eq!(nothing(&design, &place("Recording", "Doors")), None);
    // A name goes by either.
    assert_eq!(nothing(&design, &make_rule(RuleKind::Naming, "server", "SRV-#", 0)), None);
    assert_eq!(nothing(&design, &make_rule(RuleKind::Naming, "camera", "CAM-#", 0)), no("camera"));
    // Both sides are needed to keep them apart, but one is enough to miss the other.
    assert_eq!(nothing(&design, &isolate("switch", "camera")), no("camera"));
    assert_eq!(nothing(&design, &isolate("camera", "switch")), no("camera"));
    assert_eq!(nothing(&design, &connect("switch", "camera", 1)), None);
    assert_eq!(broken(&design, &connect("switch", "camera", 1)), ["sw"]);
    // Nothing there is too few.
    let two = make_rule(RuleKind::Count, "firewall", "", 2);
    assert_eq!(nothing(&design, &two), None);
    assert_eq!(evaluate_rule(&design.0, &two).and_then(|v| v.shortfall), Some(2));
    let panels = place("patch-panel", "Doors");
    assert_eq!(nothing(&design, &panels), Some("No “patch-panel” can have an address of its own.".into()));

    let more = design.device(DeviceType::Server, "db", |d| d.role = Some("Data".into()));
    assert!(
        nothing(&more, &place("server", "Doors"))
            .unwrap()
            .ends_with("“Recording”, and 1 more has a role too.")
    );
}

#[test]
fn built_in_rules_say_nothing_about_an_empty_design() {
    let mut document = Document::new("Empty");
    assert_eq!(unmatched(&document), []);
    document.invariants = BuiltIn::ALL.iter().map(|r| r.id().into()).collect();
    let words: Vec<_> = unmatched(&document).iter().map(|u| u.word).collect();
    assert_eq!(words, ["No device matches", "No device matches", "No device matches", "No subnets yet"]);
}

#[test]
fn a_type_goes_by_all_its_names_in_every_kind_of_rule() {
    let design = Design::new()
        .device(DeviceType::EndUser, "pc", |_| {})
        .device(DeviceType::AccessPoint, "ap", |_| {})
        .device(DeviceType::Switch, "sw", role("core"))
        .device(DeviceType::Mobile, "phone", |_| {})
        .links(&[("pc", "sw"), ("ap", "sw")]);
    let read = |sentence: &str| parse_rule(&design.0, sentence).unwrap();
    // The word stays as it was typed, in the singular.
    let rule = read("every access point connects to at least 2 core");
    assert_eq!((rule.from_role.as_str(), broken(&design, &rule)), ("access point", vec!["ap".to_owned()]));
    assert_eq!(read("no phones may reach desktops").to_role, "desktop");
    assert_eq!(broken(&design, &read("no PC may reach access points")), ["pc"]);
    assert_eq!(broken(&design, &read("every device is named X-#")), ["pc", "ap", "sw", "phone"]);
    assert_eq!(broken(&design, &isolate("device", "core")), ["pc", "ap"], "core reaches no other core");
    assert_eq!(evaluate_rule(&design.0, &read("at least 2 computers")).unwrap().shortfall, Some(1));
    // The same devices under two names are one rule.
    let mut document = design.0;
    document.custom_rules.insert(connect("desktop", "core", 1));
    assert!(find_restated(&document, &connect("PCs", "core", 2)).is_some());
    assert!(find_restated(&document, &connect("laptop", "core", 1)).is_none());
}

/// "Fix" moves what a rule names, so a word with two meanings names the sure one.
#[test]
fn a_word_that_can_be_read_in_two_ways_names_only_what_it_surely_means() {
    let look = |look: &'static str| move |d: &mut Device| d.set_look(look);
    let design = Design::new()
        .device(DeviceType::IpPhone, "desk phone", |_| {})
        .device(DeviceType::ConferenceUnit, "video bar", |_| {})
        .device(DeviceType::Mobile, "smartphone", |_| {})
        .device(DeviceType::Mobile, "tablet", look("tablet"))
        .device(DeviceType::Mobile, "scanner", look("scanner"))
        .device(DeviceType::PhoneSystem, "pbx", |_| {})
        .device(DeviceType::Machine, "arm", look("robot"))
        .device(DeviceType::Machine, "lathe", look("tool"))
        .device(DeviceType::PointOfSale, "till", look("till"))
        .device(DeviceType::PointOfSale, "card terminal", look("card"))
        .device(DeviceType::Isp, "provider", |_| {})
        .device(DeviceType::Cloud, "globe", look("internet"))
        .device(DeviceType::Cloud, "cloud", |_| {})
        .device(DeviceType::Switch, "switch", |_| {})
        .device(DeviceType::Storage, "tapes", look("tape"))
        .device(DeviceType::OpticalMux, "mux", |_| {})
        .device(DeviceType::EndUser, "pc", |_| {})
        .device(DeviceType::Laptop, "laptop", |_| {})
        .device(DeviceType::Generic, "box", |_| {});
    let named = |word: &str| -> Vec<String> {
        design.0.devices.iter().filter(|d| repair::plays(d, word)).map(|d| d.name.clone()).collect()
    };
    for (words, devices) in [
        ("phone,phones,telephones,desk phone,IP phones,voip", vec!["desk phone"]),
        ("smartphone,mobile phones,cell phone", vec!["smartphone"]),
        ("tablets", vec!["tablet"]),
        ("mobile", vec!["smartphone", "tablet", "scanner"]),
        ("robots", vec!["arm"]),
        ("machines", vec!["arm", "lathe"]),
        ("tills", vec!["till"]),
        ("point of sale", vec!["till", "card terminal"]),
        ("internet", vec!["provider", "globe"]),
        ("L3 switch,L2 switches,SAN,DWDM,CWDM", vec![]),
        ("switches", vec!["switch"]),
        ("desktops,PC,computers,workstation", vec!["pc"]),
        ("notebook", vec!["laptop"]),
        ("node", vec!["box"]),
    ] {
        for word in words.split(',') {
            assert_eq!(named(word), devices, "{word}");
        }
    }
    assert_eq!(named("every device").len(), 0);
    assert_eq!(named("devices").len(), design.0.devices.len());
}

#[test]
fn roles_that_people_tell_apart_stay_apart_in_a_rule() {
    for (kind, one, other) in [
        (DeviceType::EndUser, "PC", "Workstation"),
        (DeviceType::Switch, "L2 switch", "L3 switch"),
        (DeviceType::VideoRecorder, "NVR", "DVR"),
        (DeviceType::IntrusionDetection, "IDS", "IPS"),
        (DeviceType::WebApp, "Web app", "Website"),
        (DeviceType::IpPhone, "Phone", "Smartphone"),
    ] {
        let mut device = Device::new(kind, 0., 0., "layer".into());
        device.role = Some(other.into());
        assert!(!repair::plays(&device, one), "{one} is no {other}");
        assert!(repair::plays(&device, other), "{other}");
        let mut document = Document::new("Test");
        document.custom_rules.insert(connect(one, "core", 1));
        assert!(find_restated(&document, &connect(other, "core", 2)).is_none(), "{one} and {other}");
    }
}

#[test]
fn a_role_that_names_a_type_is_known_by_its_other_names_too() {
    let design = Design::new().device(DeviceType::EndUser, "a", role("PC")).device(
        DeviceType::EndUser,
        "b",
        role("Reception"),
    );
    let mut document = design.0;
    document.custom_rules.insert(make_rule(RuleKind::Isolation, "desktop", "server", 0));
    assert_eq!(unmatched(&document)[0].why, "This design has no “server”.");
    document.custom_rules = Default::default();
    document.devices.remove("a");
    document.custom_rules.insert(connect("desktop", "server", 1));
    assert!(unmatched(&document)[0].why.contains("is “Reception”"), "it has one, that goes by its role");
}
