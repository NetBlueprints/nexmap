//! What a device says about itself, pasted into an empty design.

// Helpers outside a test function may unwrap too.
#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use nexmap_import::{Group, read_text};
use nexmap_model::{Device, DeviceType, Document, Interface};

fn one(text: &str) -> (Document, Device) {
    let (doc, _) = import(text, &empty());
    assert_eq!(doc.devices.len(), 1, "{:?}", names(&doc));
    let device = doc.devices.at(0).unwrap().clone();
    (doc, device)
}

fn values(port: &Interface) -> (Option<u16>, Option<&str>, Option<&str>, Option<&str>) {
    (port.vlan, port.speed.as_deref(), port.ip.as_deref(), port.notes.as_deref())
}

fn vlans(doc: &Document) -> Vec<(i64, &str)> {
    doc.vlans.iter().map(|v| (v.vlan_id, v.name.as_str())).collect()
}

#[test]
fn interface_status_gives_vlans_speeds_and_names() {
    let (_, sw) = one(IOS_STATUS);
    assert_eq!((sw.name.as_str(), &sw.device_type), ("sw1", &DeviceType::Switch));
    assert_eq!(values(port(&sw, "Gi1/0/1")), (Some(10), Some("1G"), None, Some("Reception PC")));
    assert_eq!(values(port(&sw, "Gi1/0/2")), (Some(20), None, None, None));
    // "connected" inside a name is not the status.
    assert_eq!(port(&sw, "Gi1/0/3").notes.as_deref(), Some("not connected yet"));
    // Trunks and routed ports have no access VLAN.
    assert_eq!(values(port(&sw, "Te1/1/1")), (None, Some("10G"), None, Some("Uplink to core")));
    assert_eq!(port(&sw, "Te1/1/2").vlan, None);
}

#[test]
fn vlan_brief_gives_names_and_wrapped_port_lists() {
    let (doc, sw) = one(IOS_VLAN);
    // The token ring and FDDI leftovers are not wanted.
    assert_eq!(vlans(&doc), [(1, "default"), (10, "Front desk"), (20, "VLAN 20")]);
    for name in ["Gi1/0/1", "Gi1/0/4", "Gi1/0/5"] {
        assert_eq!(port(&sw, name).vlan, Some(10), "{name}");
    }
}

#[test]
fn ip_brief_gives_addresses() {
    let (_, sw) = one(IOS_IP);
    assert_eq!(port(&sw, "Vl10").ip.as_deref(), Some("10.0.10.1"));
    assert_eq!(port(&sw, "Gi1/0/1").ip, None);
    // Without an address, a VLAN interface is nothing to draw.
    assert!(!port_names(&sw).contains(&"Vl1"));
}

#[test]
fn a_mac_table_gives_a_vlan_only_where_one_device_was_heard() {
    let (_, sw) = one(IOS_MAC);
    assert_eq!(port(&sw, "Gi1/0/6").vlan, Some(10));
    assert_eq!(port(&sw, "Te1/1/1").vlan, None);
}

#[test]
fn inventory_gives_the_chassis_and_not_its_power_supply() {
    let (_, sw) = one(INVENTORY);
    assert_eq!(sw.vendor.as_deref(), Some("Cisco"));
    assert_eq!(sw.model.as_deref(), Some("C9300-48P"));
    assert_eq!(sw.serial.as_deref(), Some("FCW1111AAAA"));
}

#[test]
fn a_stack_says_whose_serial_number_was_kept() {
    let stack = format!(
        "{INVENTORY}\nNAME: \"Switch 2\", DESCR: \"C9300-48P\"\nPID: C9300-48P , VID: V02 , SN: FCW3333CCCC\n"
    );
    let (doc, preview) = import(&stack, &empty());
    assert!(said(&preview, "sw1 is a stack of 2. The serial number is that of member 1"));
    assert_eq!(named(&doc, "sw1").serial.as_deref(), Some("FCW1111AAAA"));
}

#[test]
fn version_names_the_device_without_a_prompt() {
    let (_, sw) = one(IOS_VERSION);
    assert_eq!(sw.name, "acc-3");
    assert_eq!(sw.model.as_deref(), Some("WS-C2960X-48TS-L"));
    // The system serial number, not the board's.
    assert_eq!(sw.serial.as_deref(), Some("FOC2222X0BB"));
}

#[test]
fn a_whole_nxos_session_is_read() {
    let (doc, sw) = one(NXOS_SESSION);
    assert_eq!(sw.name, "n9k-1");
    assert_eq!(sw.model.as_deref(), Some("C93180YC-EX"));
    assert_eq!(sw.serial.as_deref(), Some("FDO1234ABCD"));
    assert_eq!(values(port(&sw, "Eth1/1")), (Some(10), Some("10G"), None, Some("server-1")));
    assert_eq!(port(&sw, "Eth1/2").notes, None);
    // Listed under two VLANs, so it is a trunk.
    assert_eq!(port(&sw, "Eth1/48").vlan, None);
    assert_eq!(port(&sw, "Eth1/7").vlan, Some(10));
    // Its only address is how it is reached.
    assert_eq!(sw.management_ip.as_deref(), Some("10.1.10.1"));
    assert_eq!(vlans(&doc), [(10, "prod"), (20, "dev")]);
}

#[test]
fn a_whole_arista_session_is_read() {
    let (_, sw) = one(ARISTA_SESSION);
    assert_eq!(sw.vendor.as_deref(), Some("Arista"));
    assert_eq!(sw.model.as_deref(), Some("DCS-7050TX-64"));
    assert_eq!(sw.serial.as_deref(), Some("JPE00000001"));
    assert_eq!(sw.management_ip.as_deref(), Some("192.168.0.11/24"));
    assert_eq!(port(&sw, "Eth1").vlan, Some(10));
    assert_eq!(port(&sw, "Eth2").vlan, None);
    // "Ma1" in one table is "Management1" in the other.
    let management = sw.interfaces.iter().filter(|p| p.name.starts_with("Ma")).count();
    assert_eq!(management, 1);
}

#[test]
fn a_configuration_gives_names_vlans_and_ports_and_nothing_else() {
    let preview = read_text(CONFIG, &empty()).unwrap();
    let doc = applied(&preview, &empty());
    let sw = named(&doc, "access-7");
    assert_eq!(
        vlans(&doc),
        [(10, "Front desk"), (30, "VLAN 30"), (40, "VLAN 40"), (41, "VLAN 41"), (42, "VLAN 42")]
    );
    assert_eq!(values(port(sw, "Gi1/0/1")), (Some(10), Some("1G"), None, Some("Reception PC")));
    assert_eq!(port(sw, "Te1/1/1").notes.as_deref(), Some("Uplink"));
    assert_eq!(sw.management_ip.as_deref(), Some("10.0.10.1/24"));
    // Text in the login banner is not configuration.
    assert!(!port_names(sw).contains(&"Gi9/9/9"));
}

#[test]
fn passwords_and_keys_are_never_kept() {
    let config = "sw1(config)#enable secret 9 $9$HIDDENa
sw1(config)#username admin password HIDDENb
sw1#show running-config
Building configuration...
hostname sw1
!
enable password HIDDENc
username admin privilege 15 secret 9 $9$HIDDENd
snmp-server community HIDDENe RW
tacacs-server key 7 HIDDENf
crypto isakmp key HIDDENg address 192.0.2.1
!
interface GigabitEthernet1/0/1
 description camera password HIDDENh
 ip ospf message-digest-key 1 md5 7 HIDDENi
!
interface GigabitEthernet1/0/2
 description Lobby screen
!
vlan 20
 name guest psk HIDDENj
!
line vty 0 4
 password 7 HIDDENk
end
Device ID: sw2
Interface: GigabitEthernet1/0/3,  Port ID (outgoing port): GigabitEthernet1/0/3
Version :
enable secret 5 HIDDENl
";
    let (doc, preview) = import(config, &empty());
    assert_eq!(names(&doc), ["sw1", "sw2"]);
    assert_eq!(port(named(&doc, "sw1"), "Gi1/0/2").notes.as_deref(), Some("Lobby screen"));
    assert_eq!(vlans(&doc), [(20, "guest")]);
    assert!(!format!("{doc:?}").contains("HIDDEN"));
    // Two may still be ticked. Nothing else of them was read, and what is shown has none.
    let everything = stored(&doc, &preview);
    for letter in "abcdefgikl".chars() {
        assert!(!everything.contains(&format!("HIDDEN{letter}")), "{letter}");
    }
    let shown: Vec<String> =
        preview.changes.iter().map(|c| format!("{} {:?} {}", c.label, c.from, c.to)).collect();
    assert!(
        !format!("{shown:?}{:?}{:?}{:?}", preview.notes, preview.left_out, preview.withheld)
            .contains("HIDDEN")
    );
    let told: Vec<&str> = preview.withheld.iter().map(|w| w.words.as_str()).collect();
    assert_eq!(told, ["sw1, Gi1/0/1, notes: password …", "VLAN 20, name: psk …"]);
}

#[test]
fn a_banner_marked_with_a_control_character_is_skipped() {
    let config =
        CONFIG.replace("^C", "\u{3}").replace("Keep out", "interface GigabitEthernet8/8/8\nKeep out");
    let (_, sw) = one(&config);
    assert!(!port_names(&sw).iter().any(|p| p.contains("8/8") || p.contains("9/9")));
}

#[test]
fn configuration_typed_at_a_prompt_is_read_with_its_ranges() {
    let (doc, sw) = one("sw9(config)#vlan 50
sw9(config-vlan)#name Phones
sw9(config-vlan)#interface range Gi1/0/1 - 3, Gi1/0/9
sw9(config-if-range)#switchport access vlan 50
sw9(config-if-range)#end");
    assert_eq!(sw.name, "sw9");
    assert_eq!(vlans(&doc), [(50, "Phones")]);
    assert_eq!(port_names(&sw), ["Gi1/0/1", "Gi1/0/2", "Gi1/0/3", "Gi1/0/9"]);
    assert!(sw.interfaces.iter().all(|p| p.vlan == Some(50)));
}

#[test]
fn a_phone_with_a_computer_behind_it_and_a_trunk_keep_all_their_vlans() {
    let config = "sw1#show run
interface Gi1/0/1
 switchport access vlan 10
 switchport voice vlan 20
 switchport mode access
interface Gi1/0/2
 switchport trunk native vlan 40
 switchport trunk allowed vlan 10,20,40
 switchport trunk allowed vlan add 30-31
 switchport mode trunk
interface Gi1/0/3
 switchport trunk native vlan 40
 switchport trunk allowed vlan all
 switchport mode trunk
interface Gi1/0/4
 switchport access vlan 10
 switchport trunk allowed vlan 10,20
 switchport mode access
interface Gi1/0/5
 switchport trunk allowed vlan 10,20
 switchport trunk allowed vlan remove 20
 switchport mode trunk
end";
    let (doc, _) = one(config);
    let told = |name| {
        let port = port(named(&doc, "sw1"), name);
        (port.vlan, port.tagged_vlans.clone())
    };
    assert_eq!(told("Gi1/0/1"), (Some(10), vec![20]));
    assert_eq!(told("Gi1/0/2"), (Some(40), vec![10, 20, 30, 31]));
    // It carries whatever there is, and must not look like a port for one device.
    assert_eq!(told("Gi1/0/3"), (None, vec![]));
    assert_eq!(told("Gi1/0/4"), (Some(10), vec![]), "a port for one device, whatever it was before");
    assert_eq!(told("Gi1/0/5"), (None, vec![10]));

    // Pasted once more nothing is new, and another voice VLAN is a difference to look at.
    let (_, again) = import(config, &doc);
    assert_eq!(again.changes.len(), 0);
    let (after, _) = import(&config.replace("voice vlan 20", "voice vlan 21"), &doc);
    assert_eq!(
        port(named(&after, "sw1"), "Gi1/0/1").tagged_vlans,
        [20],
        "what is there wins until a person says"
    );
}

#[test]
fn a_piece_of_configuration_belongs_to_a_nameless_device() {
    let (doc, preview) =
        import("interface Gi1/0/1\n description Printer\n switchport access vlan 7", &empty());
    assert_eq!(names(&doc), ["This device"]);
    assert_eq!(port(named(&doc, "This device"), "Gi1/0/1").vlan, Some(7));
    assert!(said(&preview, "does not say which device"));
}

#[test]
fn two_configurations_without_prompts_are_two_devices() {
    let (doc, _) = import(&format!("{CONFIG}{}", CONFIG.replace("access-7", "access-8")), &empty());
    assert_eq!(names(&doc), ["access-7", "access-8"]);
}

#[test]
fn each_prompt_keeps_its_output_apart() {
    let paste = format!(
        "{IOS_STATUS}{}{}{INVENTORY}",
        IOS_VLAN.replace("sw1#", "SW1#"),
        IOS_STATUS.replace("sw1#", "sw2#")
    );
    let (doc, _) = import(&paste, &empty());
    assert_eq!(names(&doc), ["sw1", "sw2"]);
    assert_eq!(named(&doc, "sw2").serial, None);
    assert!(named(&doc, "sw1").serial.is_some());
}

#[test]
fn when_two_commands_disagree_the_live_one_wins_out_loud() {
    let paste = format!(
        "sw1#show run\ninterface GigabitEthernet1/0/1\n switchport access vlan 99\nend\n{IOS_STATUS}"
    );
    let (doc, preview) = import(&paste, &empty());
    assert_eq!(port(named(&doc, "sw1"), "Gi1/0/1").vlan, Some(10));
    assert!(said(&preview, "sw1 Gi1/0/1 VLAN is 10 in show interfaces status but 99 in running-config"));
}

#[test]
fn a_description_cut_short_is_not_a_disagreement() {
    let paste = format!("{IOS_STATUS}sw1#show run\ninterface Gi1/0/1\n description Reception PC and phone\n");
    let (doc, preview) = import(&paste, &empty());
    assert_eq!(port(named(&doc, "sw1"), "Gi1/0/1").notes.as_deref(), Some("Reception PC and phone"));
    assert_eq!(preview.notes, [""; 0]);
}

#[test]
fn neighbour_output_between_other_commands_is_still_read() {
    let paste = format!("{CDP_DETAIL_IOS}\n{IOS_VLAN}").replace("core-sw1", "sw1");
    let (doc, preview) = import(&paste, &empty());
    assert_eq!(doc.links.len(), 3);
    assert_eq!(vlans(&doc).len(), 3);
    assert!(preview.changes.iter().all(|c| c.group == Group::New));
    // The neighbour's software version is not the speaker's.
    assert_eq!(named(&doc, "sw1").model, None);
}

#[test]
fn ports_know_their_connector_and_the_module_in_them() {
    let status = include_str!("fixtures/ios_status.txt");
    let inventory = "sw1#show inventory\nNAME: \"Te1/1/2\", DESCR: \"SFP-10GBase-LR\"\n\
        PID: SFP-10G-LR , VID: V02 , SN: ABC1234ABCD\n";
    let (doc, _) = import(&format!("{status}{inventory}"), &empty());
    let ports = &named(&doc, "sw1").interfaces;
    let said = |name: &str| {
        let port = ports.iter().find(|p| p.name == name).unwrap();
        (port.kind.as_deref(), port.module.as_deref())
    };
    assert_eq!(said("Gi1/0/1"), (Some("RJ45"), None));
    assert_eq!(said("Te1/1/1"), (Some("SFP+"), Some("10gbase-sr")));
    assert_eq!(said("Te1/1/2"), (Some("SFP+"), Some("10gbase-lr")));
}
