use nexmap_engine::rules::make_rule;
use nexmap_model::{Subnet, Vlan};

use super::*;
use crate::testing::*;

fn pattern(doc: &Document) -> Link {
    Link::new("".into(), "".into(), layer(doc))
}

fn rule(doc: &mut Document, kind: RuleKind, role: &str, target: &str, minimum: usize) -> String {
    let id = format!("rule-{}", doc.custom_rules.len());
    let rule = make_rule(kind, role, target, minimum);
    doc.custom_rules.insert(CustomRule { id: id.as_str().into(), ..rule });
    id
}

fn role(doc: &mut Document, devices: &str, role: &str) {
    for id in devices.split_whitespace() {
        doc.devices.update(id, |d| d.role = Some(role.into()));
    }
}

fn told(repair: &Repair) -> Vec<&str> {
    repair.changes.iter().map(|c| c.text.as_str()).collect()
}

fn kept(repair: &Repair) -> bool {
    evaluate(&repair.document).is_empty()
}

#[test]
fn names_are_made_in_reading_order_and_skip_the_ones_in_use() {
    let mut doc = design("switch:low switch:SW-2 switch:high firewall:FW", "");
    doc.devices.update("low", |d| d.y = 300.);
    let id = rule(&mut doc, RuleKind::Naming, "switch", "SW-#", 0);
    let repair = repair_rule(&doc, &id, &pattern(&doc));
    assert_eq!(told(&repair), ["Rename high to SW-1", "Rename low to SW-3"]);
    assert!(kept(&repair) && repair.left.is_empty());

    let id = rule(&mut doc, RuleKind::Naming, "firewall", "EDGE-*", 0);
    let repair = repair_rule(&doc, &id, &pattern(&doc));
    assert_eq!((repair.changes.len(), repair.left.len()), (0, 1));
}

#[test]
fn a_device_moves_into_the_one_subnet_its_rule_names() {
    let mut doc = design("camera:C1 camera:C2 camera:C3 switch:SW", "");
    for (cidr, name, vlan) in [("10.0.20.0/29", "CCTV", 20), ("10.0.10.0/24", "Office", 10)] {
        let subnet = Subnet::new(cidr);
        doc.subnets.insert(Subnet {
            name: Some(name.into()),
            vlan_id: Some(vlan),
            gateway: (vlan == 20).then(|| "10.0.20.1".into()),
            ..subnet
        });
    }
    doc.devices.update("C1", |d| d.management_ip = Some("10.0.10.9".into()));
    doc.devices.update("C2", |d| d.management_ip = Some("10.0.20.2".into()));
    doc.devices.update("SW", |d| d.interfaces = vec![port("p1", |p| p.vlan = Some(10))]);
    join_with(&mut doc, "C2", "SW", |l| l.target_iface_id = Some("p1".into()));
    join_with(&mut doc, "C3", "SW", |l| l.vlan = Some("10".into()));

    let id = rule(&mut doc, RuleKind::Placement, "camera", "VLAN 20", 0);
    let repair = repair_rule(&doc, &id, &pattern(&doc));
    assert_eq!(
        told(&repair),
        [
            "Move C1 from 10.0.10.9 to 10.0.20.3",
            "Give C3 the address 10.0.20.4",
            "Change SW p1 from VLAN 10 to VLAN 20, for C2",
            "Change its link to SW from VLAN 10 to VLAN 20, for C3",
        ]
    );
    assert!(kept(&repair));
    let one = repair_device(&doc, &id, &"C2".into(), &pattern(&doc));
    assert_eq!((one.len(), told(&one[0]).len()), (1, 1));

    // Two subnets on the VLAN: which one is not for a program to say.
    doc.subnets.insert(Subnet { vlan_id: Some(20), ..Subnet::new("10.0.21.0/24") });
    let repair = repair_rule(&doc, &id, &pattern(&doc));
    assert!(repair.changes.iter().all(|c| c.text.starts_with("Change")));
    assert_eq!(
        repair.left,
        ["2 subnets answer to “VLAN 20”. Which one a device goes in is yours to choose."]
    );
}

#[test]
fn a_missing_device_is_copied_from_the_best_connected_one() {
    let mut doc = design("firewall:FW-1 firewall:SPARE switch:A switch:B", "FW-1");
    doc.links.retain(|_| false);
    join(&mut doc, "FW-1", "A");
    join(&mut doc, "FW-1", "B");
    let id = rule(&mut doc, RuleKind::Count, "firewall", "", 4);
    // A copy has no address, which would break this one if it were not mended too.
    doc.invariants = vec![BuiltIn::EveryDeviceAddressed.id().into()];
    for (n, device) in ["FW-1", "SPARE", "A", "B"].into_iter().enumerate() {
        doc.devices.update(device, |d| d.management_ip = Some(format!("10.0.0.{}", n + 1)));
    }
    doc.subnets.insert(Subnet::new("10.0.0.0/24"));
    let repair = repair_rule(&doc, &id, &pattern(&doc));
    assert_eq!(
        told(&repair),
        [
            "Add FW-2 beside FW-1, with its 2 links",
            "Add FW-3 beside FW-1, with its 2 links",
            "Give FW-2 the address 10.0.0.5",
            "Give FW-3 the address 10.0.0.6",
        ]
    );
    assert!(kept(&repair));
    let id = rule(&mut doc, RuleKind::Count, "router", "", 1);
    assert_eq!(
        repair_rule(&doc, &id, &pattern(&doc)).left,
        ["There is no “router” to copy yet. Add one first."]
    );
}

#[test]
fn new_links_share_the_load_and_never_break_another_rule() {
    let mut doc =
        design("switch:A1 switch:A2 switch:C1 switch:C2 switch:C3 server:SECRET", "A1-C1 C3-SECRET");
    role(&mut doc, "A1 A2", "access");
    role(&mut doc, "C1 C2 C3", "core");
    role(&mut doc, "SECRET", "internal");
    let id = rule(&mut doc, RuleKind::Connectivity, "access", "core", 2);
    rule(&mut doc, RuleKind::Isolation, "access", "internal", 0);
    let repair = repair_rule(&doc, &id, &pattern(&doc));
    assert_eq!(told(&repair), ["Connect A1 to C2", "Connect A2 to C1", "Connect A2 to C2"]);
    assert!(kept(&repair));

    let id = rule(&mut doc, RuleKind::Connectivity, "access", "core", 3);
    let repair = repair_device(&doc, &id, &"A1".into(), &pattern(&doc)).remove(0);
    assert_eq!((repair.changes.len(), repair.left.len()), (1, 1));
}

#[test]
fn a_cut_is_a_choice_and_spares_links_that_are_needed_or_locked() {
    let mut doc = design("laptop:G switch:S1 switch:S2 server:X", "G-S1 S1-S2 S2-X");
    role(&mut doc, "G", "guest");
    role(&mut doc, "X", "internal");
    let id = rule(&mut doc, RuleKind::Isolation, "guest", "internal", 0);
    let options = repair_device(&doc, &id, &"G".into(), &pattern(&doc));
    let titles: Vec<&str> = options.iter().map(|r| r.title.as_str()).collect();
    assert_eq!(titles, ["Remove the link from G to S1", "Remove the link from S1 to S2"]);
    assert!(options.iter().all(kept));

    rule(&mut doc, RuleKind::Connectivity, "guest", "switch", 1);
    let repair = repair_rule(&doc, &id, &pattern(&doc));
    assert_eq!(told(&repair), ["Remove the link from S1 to S2"]);

    let layer = layer(&doc);
    doc.layers.update(layer.as_str(), |l| l.locked = true);
    let repair = repair_rule(&doc, &id, &pattern(&doc));
    assert!(repair.changes.is_empty() && repair.left[0].contains("locked layer"));
}

#[test]
fn everything_is_put_right_in_an_order_that_holds() {
    let mut doc =
        design("isp:ISP router:R switch:S1 switch:S2 server:X laptop:G", "ISP-R R-S1 S1-X S1-G R-S2");
    role(&mut doc, "G", "guest");
    role(&mut doc, "X", "internal");
    doc.invariants = BuiltIn::ALL.iter().map(|r| r.id().into()).collect();
    doc.devices.update("X", |d| d.name.clear());
    doc.subnets.insert(Subnet { gateway: Some("10.0.0.1".into()), ..Subnet::new("10.0.0.0/24") });
    rule(&mut doc, RuleKind::Isolation, "guest", "internal", 0);
    rule(&mut doc, RuleKind::Naming, "switch", "SW-#", 0);
    rule(&mut doc, RuleKind::Count, "router", "", 2);
    let repair = repair_all(&doc, &pattern(&doc));
    let left: Vec<String> = evaluate(&repair.document).into_iter().map(|v| v.label).collect();
    assert!(left.is_empty() && repair.left.is_empty(), "{left:?} {:?} {:?}", told(&repair), repair.left);
    let names: Vec<&str> = repair.document.devices.iter().map(|d| d.name.as_str()).collect();
    let different: HashSet<&&str> = names.iter().collect();
    assert_eq!(different.len(), names.len(), "{names:?}");
    // The first switches keep the first numbers. Their copies come after them.
    assert_eq!(repair.document.devices.get("S1").unwrap().name, "SW-1");
}

#[test]
fn copies_of_a_vlan_get_safe_new_numbers_and_none_is_lost() {
    let mut doc = Document::new("VLANs");
    for (id, number) in [("z", 20), ("a", 20), ("b", 20), ("c", 1001), ("d", 1001), ("e", 4094), ("f", 4094)]
    {
        doc.vlans.insert(Vlan { id: id.into(), ..Vlan::new(number, id) });
    }
    // 21 is in use on a trunk, though nobody has listed it.
    let mut link = Link::new("x".into(), "y".into(), "l".into());
    link.vlan = Some("20-21, 30".into());
    doc.links.insert(link);
    let plan = plan_vlan_numbers(&doc);
    renumber_vlans(&mut doc, &plan);
    let numbers: Vec<(&str, i64)> = doc.vlans.iter().map(|v| (v.id.as_str(), v.vlan_id)).collect();
    // The first listed keeps its number, and neither 1 nor 1002 to 1005 is given out.
    let expected = [("z", 20), ("a", 22), ("b", 23), ("c", 1001), ("d", 1006), ("e", 4094), ("f", 2)];
    assert_eq!(numbers, expected);
    assert!(plan_vlan_numbers(&doc).is_empty());
}

#[test]
#[ignore = "a measurement, which depends on the machine"]
fn time_repairs_in_a_large_design() {
    let mut doc = crate::testing::large();
    rule(&mut doc, RuleKind::Naming, "switch", "SW-#", 0);
    rule(&mut doc, RuleKind::Connectivity, "server", "switch", 6);
    rule(&mut doc, RuleKind::Isolation, "end-user", "server", 0);
    doc.invariants = BuiltIn::ALL.iter().map(|r| r.id().into()).collect();
    let start = std::time::Instant::now();
    let repair = repair_all(&doc, &pattern(&doc));
    println!("{} changes in {:.0?}", repair.changes.len(), start.elapsed());
}
