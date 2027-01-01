//! Command output merged into a design that already has devices in it.

// Helpers outside a test function may unwrap too.
#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use nexmap_import::{Change, Group, MatchedBy, Output, Preview, Source, Target, read_text};
use nexmap_model::{
    Device, DeviceType, Document, Editor, Id, Interface, Link, LinkMode, PortRef, RackCable, Vlan,
};

const STATUS: &str = "sw1#show interfaces status
Port      Name               Status       Vlan       Duplex  Speed Type
Gi1/0/1   Reception          connected    10         a-full a-1000 10/100/1000BaseTX
Gi1/0/2                      connected    20         a-full a-100 10/100/1000BaseTX
";
const CDP: &str = "sw1#show cdp neighbors detail
Device ID: sw2.corp.example
  IP address: 10.0.0.2
Platform: cisco WS-C3850-48P,  Capabilities: Switch IGMP
Interface: GigabitEthernet1/0/24,  Port ID (outgoing port): GigabitEthernet1/0/1
";
const VLANS: &str = "sw1#show vlan brief
VLAN Name                             Status    Ports
10   Cameras                          active
20   VLAN0020                         active
30   Guest                            active
40   VLAN0040                         active
";

fn output(preview: &mut Preview) -> &mut Output {
    match &mut preview.source {
        Source::Output(output) => output,
        other => panic!("not command output: {other:?}"),
    }
}

/// Points the pasted device `name` at `target`.
fn choose(preview: &mut Preview, name: &str, target: Target, document: &Document) {
    let output = output(preview);
    let key = output.devices().iter().find(|d| d.name == name).unwrap().key.clone();
    output.choose(&key, target);
    preview.refresh(document);
}

type Brief<'a> = (Group, &'a str, &'a str, Option<&'a str>, &'a str);

fn brief(changes: &[Change]) -> Vec<Brief<'_>> {
    changes.iter().map(|c| (c.group, &*c.section, &*c.label, c.from.as_deref(), &*c.to)).collect()
}

fn link_changes(preview: &Preview) -> Vec<&Change> {
    preview.changes.iter().filter(|c| c.section == "Links").collect()
}

fn found(text: &str, document: &Document) -> (Target, Option<MatchedBy>, usize) {
    let mut preview = read_text(text, document).unwrap();
    let first = output(&mut preview).matches(document).remove(0);
    (first.target, first.by, first.candidates.len())
}

#[test]
fn new_changed_and_conflicting_values_are_told_apart() {
    use Group::{Changed, Conflict, New};
    let mut sw1 = switch("sw1", &["GigabitEthernet1/0/1", "Gi1/0/2"]);
    sw1.model = Some("C9300".into());
    sw1.management_ip = Some("10.0.0.9".into());
    (sw1.interfaces[0].vlan, sw1.interfaces[0].speed) = (Some(10), Some("1 Gbps".into()));
    sw1.interfaces[1].vlan = Some(30);
    let doc = design(vec![sw1], vec![], vec![Vlan::new(10, "Users")]);
    let paste = format!(
        "{STATUS}sw1#show inventory
NAME: \"1\", DESCR: \"C9300-48P\"
PID: C9300-48P , VID: V02 , SN: FCW1111AAAA
sw1#show run
interface mgmt0
 ip address 10.0.0.9 255.255.255.0
end
"
    );
    let preview = read_text(&paste, &doc).unwrap();
    assert_eq!(
        brief(&preview.changes),
        [
            (New, "sw1", "Vendor", None, "Cisco"),
            (Changed, "sw1", "Model", Some("C9300"), "C9300-48P"),
            (New, "sw1", "Serial", None, "FCW1111AAAA"),
            (Changed, "sw1", "Management IP", Some("10.0.0.9"), "10.0.0.9/24"),
            (New, "sw1", "GigabitEthernet1/0/1", None, "RJ45 · “Reception”"),
            (Conflict, "sw1", "Gi1/0/2 VLAN", Some("30"), "20"),
            (New, "sw1", "Gi1/0/2", None, "100M · RJ45"),
            (New, "sw1", "mgmt0", None, "New port"),
        ]
    );
    // Only conflicts wait for a decision.
    assert!(preview.changes.iter().all(|c| c.on == (c.group != Conflict)));

    let after = applied(&preview, &doc);
    let sw1 = named(&after, "sw1");
    assert_eq!(sw1.management_ip.as_deref(), Some("10.0.0.9/24"));
    assert_eq!(port(sw1, "Gi1/0/2").vlan, Some(30));
    assert_eq!(port(sw1, "Gi1/0/2").speed.as_deref(), Some("100M"));
}

#[test]
fn a_conflict_is_applied_once_it_is_turned_on() {
    let mut sw1 = switch("sw1", &["Gi1/0/1"]);
    sw1.interfaces[0].notes = Some("Mine".into());
    let doc = design(vec![sw1], vec![], vec![]);
    let mut preview = read_text(STATUS, &doc).unwrap();
    assert_eq!(port(named(&applied(&preview, &doc), "sw1"), "Gi1/0/1").notes.as_deref(), Some("Mine"));
    for change in &mut preview.changes {
        change.on = true;
    }
    let after = applied(&preview, &doc);
    assert_eq!(port(named(&after, "sw1"), "Gi1/0/1").notes.as_deref(), Some("Reception"));
    assert_eq!(port(named(&after, "sw1"), "Gi1/0/1").vlan, Some(10));
}

#[test]
fn an_import_is_one_step_to_undo() {
    let doc = design(vec![switch("sw1", &["Gi1/0/1"])], vec![], vec![]);
    let preview = read_text(&format!("{STATUS}{CDP}{VLANS}"), &doc).unwrap();
    let mut editor = Editor::new(doc.clone());
    let mut done = Default::default();
    assert!(editor.edit("Import command output", |doc| done = preview.apply(doc)));
    assert_eq!((done.devices.len(), done.links, done.vlans), (1, 1, 4));
    assert_ne!(*editor.document(), doc);
    editor.undo();
    assert_eq!(*editor.document(), doc);
}

#[test]
fn pasting_the_same_thing_again_changes_nothing() {
    let paste = format!(
        "{STATUS}{CDP}sw1#show vlan brief\nVLAN Name                             Status    Ports\n10   Front desk                       active    Gi1/0/1\n"
    );
    let (doc, _) = import(&paste, &empty());
    assert_eq!((doc.devices.len(), doc.links.len()), (2, 1));
    assert_eq!(brief(&read_text(&paste, &doc).unwrap().changes), []);
    // Nor when the design writes the name in capitals and with a domain.
    let mut renamed = doc.clone();
    let id = named(&doc, "sw1").id.clone();
    renamed.devices.update(id.as_str(), |d| d.name = "SW1.corp.example".into());
    assert_eq!(brief(&read_text(&paste, &renamed).unwrap().changes), []);
}

#[test]
fn devices_are_found_by_name_whatever_the_case_or_domain() {
    let sw = switch("SW1.corp.example", &[]);
    let id = sw.id.clone();
    let doc = design(vec![switch("sw10", &[]), sw], vec![], vec![]);
    assert_eq!(found(STATUS, &doc), (Target::Existing(id), Some(MatchedBy::Name), 1));
    let other = design(vec![switch("sw10", &[])], vec![], vec![]);
    assert_eq!(found(STATUS, &other), (Target::New, None, 0));
}

#[test]
fn an_exact_name_wins_and_a_tie_is_left_to_the_person() {
    let exact = switch("sw1", &[]);
    let id = exact.id.clone();
    let doc = design(vec![switch("sw1.a.example", &[]), exact], vec![], vec![]);
    assert_eq!(found(STATUS, &doc).0, Target::Existing(id));
    let tie = design(vec![switch("sw1.a.example", &[]), switch("sw1.b.example", &[])], vec![], vec![]);
    assert_eq!(found(STATUS, &tie), (Target::LeaveOut, None, 2));
    let preview = read_text(STATUS, &tie).unwrap();
    assert!(preview.changes.is_empty());
    assert!(said(&preview, "\"sw1\" could be more than one device"));
}

#[test]
fn a_renamed_device_is_found_by_serial_number_or_address() {
    let inventory = "sw1#show inventory\nNAME: \"1\", DESCR: \"x\"\nPID: WS-1 , VID: V1 , SN: FOC1234\n";
    let renamed = Device { serial: Some("foc1234".into()), ..switch("Lobby switch", &[]) };
    let id = renamed.id.clone();
    let doc = design(vec![renamed], vec![], vec![]);
    assert_eq!(found(inventory, &doc), (Target::Existing(id), Some(MatchedBy::Serial), 1));

    let dist = Device { management_ip: Some("10.0.0.2/24".into()), ..switch("Dist", &[]) };
    let id = dist.id.clone();
    let doc = design(vec![dist], vec![], vec![]);
    let mut preview = read_text(CDP, &doc).unwrap();
    let matches = output(&mut preview).matches(&doc);
    assert!(
        matches.iter().any(|m| m.by == Some(MatchedBy::Address) && m.target == Target::Existing(id.clone()))
    );
}

#[test]
fn two_pasted_devices_are_never_folded_into_one() {
    let one = |site: &str, serial: &str| {
        format!(
            "sw1.{site}.example#show inventory\nNAME: \"1\", DESCR: \"x\"\nPID: WS-C3850-48T  , VID: V01, SN: {serial}\n"
        )
    };
    let paste = one("east", "AAA111") + &one("west", "BBB222");
    let sw1 = switch("sw1", &[]);
    let id = sw1.id.clone();
    let doc = design(vec![sw1], vec![], vec![]);
    let mut preview = read_text(&paste, &doc).unwrap();
    assert!(preview.changes.is_empty());
    assert!(
        output(&mut preview).matches(&doc).iter().all(|m| m.is_unclear() && m.candidates == [id.clone()])
    );
    // Pointing both at it by hand still lands only the latest.
    choose(&mut preview, "sw1.east.example", Target::Existing(id.clone()), &doc);
    choose(&mut preview, "sw1.west.example", Target::Existing(id), &doc);
    let after = applied(&preview, &doc);
    assert_eq!(names(&after), ["sw1"]);
    assert_eq!(named(&after, "sw1").serial.as_deref(), Some("BBB222"));
}

#[test]
fn a_switch_and_its_mention_as_a_neighbour_are_one_device() {
    let paste = format!(
        "sw2#show inventory\nNAME: \"1\", DESCR: \"x\"\nPID: WS-C3850-48T  , VID: V01, SN: AAA111\n{CDP}"
    );
    let (doc, _) = import(&paste, &empty());
    assert_eq!(names(&doc), ["sw1", "sw2"]);
    let sw2 = named(&doc, "sw2");
    assert_eq!((sw2.serial.as_deref(), sw2.management_ip.as_deref()), (Some("AAA111"), Some("10.0.0.2")));
}

#[test]
fn a_different_name_is_a_conflict_unless_the_old_one_says_nothing() {
    for (name, group) in [("Closet 4", Group::Conflict), ("Switch", Group::Changed)] {
        let other = switch(name, &[]);
        let id = other.id.clone();
        let doc = design(vec![other], vec![], vec![]);
        let mut preview = read_text(STATUS, &doc).unwrap();
        choose(&mut preview, "sw1", Target::Existing(id), &doc);
        assert_eq!(brief(&preview.changes)[0], (group, name, "Name", Some(name), "sw1"));
    }
}

#[test]
fn output_without_a_name_is_taken_to_be_the_selected_device() {
    let sw = switch("Closet", &["Gi1/0/1"]);
    let id = sw.id.clone();
    let doc = design(vec![sw], vec![], vec![]);
    let mut preview = read_text("interface Gi1/0/1\n switchport access vlan 7", &doc).unwrap();
    output(&mut preview).selected = Some(id);
    preview.refresh(&doc);
    let after = applied(&preview, &doc);
    assert_eq!(names(&after), ["Closet"]);
    assert_eq!(port(named(&after, "Closet"), "Gi1/0/1").vlan, Some(7));
}

#[test]
fn choices_survive_a_refresh() {
    let doc = design(vec![switch("sw1", &["Gi1/0/1"])], vec![], vec![]);
    let mut preview = read_text(STATUS, &doc).unwrap();
    preview.changes[0].on = false;
    let id = preview.changes[0].id.clone();
    choose(&mut preview, "sw1", Target::LeaveOut, &doc);
    assert!(preview.changes.is_empty());
    let sw1 = named(&doc, "sw1").id.clone();
    choose(&mut preview, "sw1", Target::Existing(sw1), &doc);
    assert!(!preview.changes.iter().find(|c| c.id == id).unwrap().on);
    assert!(preview.changes.iter().filter(|c| c.id != id).all(|c| c.on));
}

#[test]
fn the_address_a_device_is_reached_on_is_not_stored_twice() {
    let (_, one_address) = import(
        "sw1#show ip interface brief
Interface              IP-Address      OK? Method Status                Protocol
Vlan10                 10.0.10.1       YES NVRAM  up                    up
",
        &empty(),
    );
    let doc = applied(&one_address, &empty());
    let sw = named(&doc, "sw1");
    assert_eq!((sw.management_ip.as_deref(), sw.interfaces.len()), (Some("10.0.10.1"), 0));
    // With two, neither is known to be the one.
    let (doc, _) = import(
        "sw1#show ip interface brief
Interface              IP-Address      OK? Method Status                Protocol
Vlan10                 10.0.10.1       YES NVRAM  up                    up
Vlan20                 10.0.20.1       YES NVRAM  up                    up
",
        &empty(),
    );
    let sw = named(&doc, "sw1");
    assert_eq!((sw.management_ip.as_deref(), port_names(sw)), (None, vec!["Vl10", "Vl20"]));
}

fn pair() -> (Device, Device) {
    (switch("sw1", &["Gi1/0/24"]), switch("sw2", &["Gi1/0/1"]))
}

fn link(a: &Device, b: &Device) -> Link {
    Link::new(a.id.clone(), b.id.clone(), Id::from("layer"))
}

#[test]
fn a_drawn_link_gets_its_ports_whichever_way_round_it_was_drawn() {
    let (a, b) = pair();
    for drawn in [link(&a, &b), link(&b, &a)] {
        let doc = design(vec![a.clone(), b.clone()], vec![drawn], vec![]);
        let (after, preview) = import(CDP, &doc);
        assert_eq!(link_changes(&preview).len(), 1);
        assert_eq!(links(&after), ["sw1:Gi1/0/24 - sw2:Gi1/0/1"]);
        let link = after.links.at(0).unwrap();
        let ports = [link.source_iface_id.clone(), link.target_iface_id.clone()];
        for port in [&a.interfaces[0].id, &b.interfaces[0].id] {
            assert!(ports.contains(&Some(port.clone())));
        }
    }
}

#[test]
fn a_link_is_recognised_by_its_typed_port_labels() {
    let (a, b) = pair();
    let mut drawn = link(&a, &b);
    drawn.source_interface = Some("GigabitEthernet1/0/24".into());
    drawn.target_interface = Some("gi1/0/1".into());
    let doc = design(vec![a, b], vec![drawn], vec![]);
    assert!(link_changes(&read_text(CDP, &doc).unwrap()).is_empty());
}

#[test]
fn a_port_that_is_cabled_elsewhere_in_the_design_is_a_conflict() {
    let (a, b) = pair();
    let c = switch("sw3", &[]);
    let mut drawn = link(&a, &c);
    drawn.source_iface_id = Some(a.interfaces[0].id.clone());
    let doc = design(vec![a, b, c], vec![drawn], vec![]);
    let (after, preview) = import(CDP, &doc);
    let change = link_changes(&preview)[0];
    assert_eq!((change.group, change.from.as_deref()), (Group::Conflict, Some("sw1 ↔ sw3")));
    assert_eq!(after.links.len(), 1);
}

#[test]
fn a_guessed_link_is_confirmed_by_neighbour_output() {
    let (a, b) = pair();
    let mut drawn = link(&a, &b);
    drawn.inferred = Some(true);
    drawn.source_interface = Some("Vlan10".into());
    let (after, _) = import(CDP, &design(vec![a, b], vec![drawn], vec![]));
    assert_eq!(links(&after), ["sw1:Gi1/0/24 - sw2:Gi1/0/1"]);
    assert_eq!(after.links.at(0).unwrap().inferred, None);
}

#[test]
fn a_link_to_a_device_that_is_left_out_is_left_out_too() {
    let mut preview = read_text(CDP, &empty()).unwrap();
    let new = |c: &&mut Change| c.label == "New device" && c.section == "sw2.corp.example";
    preview.changes.iter_mut().find(new).unwrap().on = false;
    assert_eq!(preview.chosen().map(|c| c.label.as_str()).collect::<Vec<_>>(), ["New device"]);
    let after = applied(&preview, &empty());
    assert_eq!((names(&after), after.links.len()), (vec!["sw1"], 0));

    let mut preview = read_text(CDP, &empty()).unwrap();
    choose(&mut preview, "sw2.corp.example", Target::LeaveOut, &empty());
    assert_eq!(preview.changes.iter().map(|c| c.section.as_str()).collect::<Vec<_>>(), ["sw1"]);
}

#[test]
fn a_trunk_port_makes_a_trunk_link_and_no_access_vlan() {
    let paste = format!(
        "{CDP}sw1#show run\ninterface GigabitEthernet1/0/24\n switchport access vlan 5\n switchport mode trunk\nend"
    );
    let (doc, _) = import(&paste, &empty());
    assert_eq!(doc.links.at(0).unwrap().mode, Some(LinkMode::Trunk));
    assert_eq!(port(named(&doc, "sw1"), "Gi1/0/24").vlan, None);
}

/// The configuration and the neighbours in two pastes, in either order.
#[test]
fn a_trunk_is_kept_when_a_switch_is_pasted_in_two_parts() {
    let config = |held: &str| {
        format!("hostname sw1\ninterface GigabitEthernet1/0/24\n switchport mode trunk\n{held}end\n")
    };
    let run = |text: &str, document: &Document| {
        let preview = read_text(text, document).unwrap();
        let mut after = document.clone();
        preview.apply(&mut after);
        (after, preview.left_out.join("\n"))
    };
    let modes = |d: &Document| d.links.iter().map(|l| l.mode.clone()).collect::<Vec<_>>();

    let (linked, _) = run(CDP, &Document::new("d"));
    assert_eq!(modes(&linked), [None]);
    let (after, left_out) = run(&config(""), &linked);
    assert_eq!((modes(&after), left_out.as_str()), (vec![Some(LinkMode::Trunk)], ""));
    assert!(read_text(&config(""), &after).unwrap().changes.is_empty());

    // Its VLANs are on the port, so the link knows. Without them it is said that this is left out.
    let (alone, left_out) = run(&config(""), &Document::new("d"));
    assert!(left_out.contains("sw1: Gi1/0/24 is a trunk."), "{left_out}");
    assert_eq!(modes(&run(CDP, &alone).0), [None]);
    let (alone, _) = run(&config(" switchport trunk allowed vlan 10,20\n"), &Document::new("d"));
    assert_eq!(modes(&run(CDP, &alone).0), [Some(LinkMode::Trunk)]);
}

#[test]
fn an_arp_table_and_a_mac_table_find_the_port_a_host_is_on() {
    let paste = "core#show ip arp
Internet  10.0.10.20              5   aabb.ccdd.0020  ARPA   Vlan10
Internet  10.0.10.21              5   aabb.ccdd.0021  ARPA   Vlan10
acc1#show mac address-table
Vlan    Mac Address       Type        Ports
  10    aabb.ccdd.0020    DYNAMIC     Gi1/0/7
  10    aabb.ccdd.0021    DYNAMIC     Gi1/0/48
  10    aabb.ccdd.0099    DYNAMIC     Gi1/0/48
";
    let (doc, _) = import(paste, &empty());
    // The other host is behind a port that heard two devices, so it stays on the VLAN.
    assert_eq!(links(&doc), ["10.0.10.20: - acc1:Gi1/0/7", "10.0.10.21: - core:Vl10"]);
    assert!(doc.links.iter().all(|l| l.inferred == Some(true)));
}

#[test]
fn a_host_in_the_design_is_found_by_its_address() {
    let printer =
        Device { management_ip: Some("10.0.10.20".into()), ..device("Lobby printer", DeviceType::Printer) };
    let doc = design(vec![printer], vec![], vec![]);
    let paste = "core#show ip arp\nInternet  10.0.10.20    5   aabb.ccdd.0020  ARPA   Vlan10\n";
    let preview = read_text(paste, &doc).unwrap();
    let labels: Vec<_> = preview.changes.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["New device", "core Vl10 ↔ Lobby printer"]);
}

#[test]
fn vlan_names_fill_placeholders_and_flag_differences() {
    let vlans = vec![Vlan::new(10, "VLAN 10"), Vlan::new(20, "Voice"), Vlan::new(30, "Visitors")];
    let doc = design(vec![switch("sw1", &[])], vec![], vlans);
    let preview = read_text(VLANS, &doc).unwrap();
    assert_eq!(
        brief(&preview.changes),
        [
            (Group::Changed, "VLANs", "VLAN 10 name", Some("VLAN 10"), "Cameras"),
            (Group::Conflict, "VLANs", "VLAN 30 name", Some("Visitors"), "Guest"),
            (Group::New, "VLANs", "VLAN 40", None, "VLAN 40"),
        ]
    );
}

#[test]
fn new_devices_land_below_the_design_with_everything_known() {
    let far = Device { x: 500., y: 900., ..switch("other", &[]) };
    let bottom = far.y + far.height;
    let (doc, _) = import(&format!("{STATUS}{CDP}"), &design(vec![far], vec![], vec![]));
    let new = [named(&doc, "sw1"), named(&doc, "sw2.corp.example")];
    assert!(new.iter().all(|d| d.y > bottom && d.x >= 500.));
    assert_ne!((new[0].x, new[0].y), (new[1].x, new[1].y));
    assert_eq!(new[0].device_type, DeviceType::Switch);
    assert_eq!(port_names(new[0]), ["Gi1/0/1", "Gi1/0/2", "Gi1/0/24"]);
}

#[test]
fn the_front_port_is_used_when_the_rear_one_has_the_same_name() {
    let mut panel = switch("sw1", &["Gi1/0/1", "Gi1/0/1"]);
    panel.interfaces[0].side = Some(nexmap_model::Face::Rear);
    let front = panel.interfaces[1].id.clone();
    let (doc, _) = import(STATUS, &design(vec![panel], vec![], vec![]));
    let ports: Vec<&Interface> =
        named(&doc, "sw1").interfaces.iter().filter(|p| p.vlan == Some(10)).collect();
    assert_eq!(ports.iter().map(|p| &p.id).collect::<Vec<_>>(), [&front]);
}

#[test]
fn a_design_that_changed_since_the_preview_is_not_damaged() {
    let (a, b) = pair();
    let doc = design(vec![a.clone(), b.clone()], vec![], vec![]);
    let preview = read_text(&format!("{STATUS}{CDP}"), &doc).unwrap();
    let mut later = doc.clone();
    later.remove_devices(&[b.id].into());
    preview.apply(&mut later);
    assert_eq!((names(&later), later.links.len()), (vec!["sw1"], 0));
}

/// What a switch says of its ports, in the order it says it, and of its neighbours.
fn status(name: &str, ports: &[&str]) -> String {
    let rows: String = ports
        .iter()
        .map(|p| {
            format!(
                "{p:<10}{:<19}{:<13}{:<11}{:<8}{:<6}{}\n",
                "", "connected", "1", "a-full", "a-1000", "10/100/1000BaseTX"
            )
        })
        .collect();
    let head = "Port      Name               Status       Vlan       Duplex  Speed Type";
    format!("{name}#show interfaces status\n{head}\n{rows}")
}

fn neighbour(name: &str, port: &str, other: &str) -> String {
    format!(
        "{name}#show cdp neighbors detail\nDevice ID: {other}\nPlatform: cisco C9200L,  Capabilities: Switch IGMP\nInterface: {port},  Port ID (outgoing port): GigabitEthernet1/0/24\n"
    )
}

fn ports_of(device: &Device) -> Vec<&str> {
    device.interfaces.iter().map(|p| p.name.as_str()).collect()
}

fn count_up(head: &str, last: usize) -> Vec<String> {
    (1..=last).map(|n| format!("{head}{n}")).collect()
}

/// In the picture of a rack, the first port of a device is in its first hole.
#[test]
fn ports_come_in_the_order_of_their_numbers_whatever_is_pasted_first() {
    let copper = count_up("Gi1/0/", 48);
    let ports: Vec<&str> = copper.iter().map(String::as_str).chain(["Te1/1/1", "Te1/1/2"]).collect();
    let mut mixed = ports.clone();
    mixed.reverse();
    mixed.swap(3, 30);
    let near =
        neighbour("sw1", "GigabitEthernet1/0/48", "sw2") + &neighbour("sw1", "GigabitEthernet1/0/47", "fw");
    for text in [
        status("sw1", &ports),
        status("sw1", &mixed),
        near.clone() + &status("sw1", &ports),
        status("sw1", &ports) + &near,
    ] {
        let mut doc = empty();
        read_text(&text, &doc).unwrap().apply(&mut doc);
        let sw1 = doc.devices.iter().find(|d| d.name == "sw1").unwrap();
        assert_eq!(ports_of(sw1), ports);
        // The links know their ports still.
        for link in doc.links.iter().filter(|l| l.touches(&sw1.id)) {
            let end = [&link.source_iface_id, &link.target_iface_id];
            let port = sw1.interfaces.iter().find(|p| end.contains(&&Some(p.id.clone()))).unwrap();
            assert!(["Gi1/0/47", "Gi1/0/48"].contains(&port.name.as_str()));
        }
    }
    // One after the other: the second finds the device that the first has made.
    for texts in [[near.clone(), status("sw1", &ports)], [status("sw1", &ports), near]] {
        let mut doc = empty();
        for text in texts {
            read_text(&text, &doc).unwrap().apply(&mut doc);
        }
        assert_eq!(ports_of(doc.devices.iter().find(|d| d.name == "sw1").unwrap()), ports);
    }
}

#[test]
fn each_unit_of_a_stack_has_its_uplinks_after_its_copper() {
    let one = |unit: usize| {
        let mut all = count_up(&format!("Gi{unit}/0/"), 24);
        all.extend(count_up(&format!("Gi{unit}/1/"), 4));
        all.extend(count_up(&format!("Te{unit}/1/"), 4));
        all
    };
    let want: Vec<String> = one(1).into_iter().chain(one(2)).collect();
    let mut said: Vec<&str> = want.iter().map(String::as_str).collect();
    said.sort_unstable();
    let mut doc = empty();
    let text = neighbour("sw1", "TenGigabitEthernet2/1/4", "core") + &status("sw1", &said);
    read_text(&text, &doc).unwrap().apply(&mut doc);
    assert_eq!(ports_of(doc.devices.iter().find(|d| d.name == "sw1").unwrap()), want);
}

/// The way to a port is another one once the port is drawn elsewhere, so an estimate for the wrong
/// hole goes. What somebody typed stays, and is named.
#[test]
fn lengths_estimated_for_the_wrong_holes_are_estimated_anew() {
    use nexmap_engine::LengthUnit::Metres;
    let copper = count_up("Gi1/0/", 48);
    let right: Vec<&str> = copper.iter().map(String::as_str).collect();
    let wrong: Vec<&str> = right[40..].iter().chain(&right[..40]).copied().collect();
    let rack = nexmap_model::Rack { id: "r".into(), ..nexmap_model::Rack::new("R1", 42) };
    let racked = |name: &str, ports: &[&str], ru: i32| Device {
        rack_id: Some("r".into()),
        ru: Some(ru),
        ru_span: Some(1),
        ..switch(name, ports)
    };
    let mut doc = design(vec![racked("sw1", &wrong, 20), racked("sw2", &wrong, 14)], vec![], vec![]);
    doc.racks.insert(rack);
    let ends = |doc: &Document, name: &str| {
        let device = doc.devices.iter().find(|d| d.name == name).unwrap();
        let end = |p: &Interface| PortRef { device_id: device.id.clone(), iface_id: p.id.clone() };
        device.interfaces.iter().map(end).collect::<Vec<_>>()
    };
    let (a, b) = (ends(&doc, "sw1"), ends(&doc, "sw2"));
    // The first eight holes have the last ports in them. The other end is in the same hole.
    for i in 0..8 {
        let id =
            nexmap_rack::cabling::connect(&mut doc, a[i].clone(), b[i].clone(), "#64748b", Metres).unwrap();
        match i {
            // Two that somebody measured, and one from a file that does not say.
            0 | 1 => drop(doc.rack_cables.update(id.as_str(), |c| c.give_length(Some(9.9)))),
            2 => drop(doc.rack_cables.update(id.as_str(), |c| c.estimated_ft = None)),
            _ => {}
        }
    }
    let lengths = |doc: &Document| doc.rack_cables.iter().map(|c| c.length_ft).collect::<Vec<_>>();
    let before = lengths(&doc);
    let mut preview = read_text(&status("sw1", &right), &doc).unwrap();
    let order = preview.changes.iter_mut().find(|c| c.label == "Order of the ports").unwrap();
    order.on = true;
    let applied = preview.apply(&mut doc);
    let after = lengths(&doc);
    assert_eq!((applied.lengths.anew.len(), applied.lengths.typed.len()), (6, 2));
    assert_eq!(
        applied.lengths.words().unwrap(),
        "6 cables now end in another place, so their lengths are estimated anew: sw1 Gi1/0/43 to sw2 Gi1/0/43; \
         sw1 Gi1/0/44 to sw2 Gi1/0/44; and 4 more. 2 lengths you typed stay. Look at them: \
         sw1 Gi1/0/41 to sw2 Gi1/0/41; sw1 Gi1/0/42 to sw2 Gi1/0/42."
    );
    assert_eq!(after[..2], before[..2]);
    // Each is what a new cable between the same two ports gets.
    let fleet = nexmap_rack::Fleet::new(&doc);
    let anew = nexmap_rack::cabling::Lengths::new(&fleet, Metres);
    for (i, cable) in doc.rack_cables.iter().enumerate().skip(2) {
        assert_eq!(after[i], anew.between(&cable.a_end, &cable.b_end));
        assert_ne!(after[i], before[i]);
        assert_eq!(cable.is_estimated(), Some(true));
    }
}

/// Up to 0.8.0 a paste could put ports into the wrong holes. A cable is in a port and not in a hole,
/// so the order can be put right without taking one out, and only if somebody says so.
#[test]
fn a_project_saved_with_ports_in_the_wrong_order_is_put_right_when_asked() {
    let copper = count_up("Gi1/0/", 48);
    let right: Vec<&str> = copper.iter().map(String::as_str).collect();
    let wrong: Vec<&str> = ["Gi1/0/48", "Gi1/0/47"].into_iter().chain(right[..46].iter().copied()).collect();
    let text = status("sw1", &right) + &neighbour("sw1", "GigabitEthernet1/0/48", "sw2");
    let mut doc = design(vec![switch("sw1", &wrong), switch("sw2", &["Gi1/0/24"])], vec![], vec![]);
    let [sw1, sw2] = ["sw1", "sw2"].map(|n| doc.devices.iter().find(|d| d.name == n).unwrap().clone());
    let end = |d: &Device| PortRef { device_id: d.id.clone(), iface_id: d.interfaces[0].id.clone() };
    doc.rack_cables.insert(RackCable::new(end(&sw1), end(&sw2), "#64748b"));

    let mut preview = read_text(&text, &doc).unwrap();
    let order = preview.changes.iter().position(|c| c.label == "Order of the ports").unwrap();
    let change = &preview.changes[order];
    assert_eq!((change.group, change.on), (Group::Conflict, false));
    assert_eq!(change.from.as_deref(), Some("Gi1/0/48, Gi1/0/47, Gi1/0/1, Gi1/0/2, …"));
    assert_eq!(change.to, "Gi1/0/1, Gi1/0/2, Gi1/0/3, Gi1/0/4, …");
    // Without a word from anybody, nothing moves.
    let mut same = doc.clone();
    preview.apply(&mut same);
    assert_eq!(ports_of(same.devices.get(sw1.id.as_str()).unwrap()), wrong);

    preview.changes[order].on = true;
    preview.apply(&mut doc);
    let after = doc.devices.get(sw1.id.as_str()).unwrap();
    assert_eq!(ports_of(after), right);
    let cable = doc.rack_cables.at(0).unwrap();
    let port = after.interfaces.iter().find(|p| p.id == cable.a_end.iface_id).unwrap();
    assert_eq!((port.name.as_str(), &cable.a_end), ("Gi1/0/48", &end(&sw1)));
    let again = read_text(&text, &doc).unwrap();
    assert!(again.changes.iter().all(|c| c.label != "Order of the ports"));

    // Before anything is plugged in, the ports that a paste adds bring the order along.
    let mut fresh = design(vec![switch("sw1", &["Gi1/0/48", "Gi1/0/47"])], vec![], vec![]);
    let preview = read_text(&text, &fresh).unwrap();
    assert!(preview.changes.iter().any(|c| c.label == "Order of the ports" && c.on));
    preview.apply(&mut fresh);
    assert_eq!(ports_of(fresh.devices.iter().find(|d| d.name == "sw1").unwrap()), right);
}
