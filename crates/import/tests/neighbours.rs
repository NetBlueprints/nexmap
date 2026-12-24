//! CDP and LLDP neighbours and ARP tables, pasted into an empty design.

// Helpers outside a test function may unwrap too.
#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use nexmap_import::{Command, ImportError, detect_commands, limits, read_text};
use nexmap_model::DeviceType;

#[test]
fn cdp_detail_draws_the_speaker_and_its_neighbours() {
    let (doc, preview) = import(CDP_DETAIL_IOS, &empty());
    assert_eq!(names(&doc), ["SEP001122334455", "ap-lobby", "core-sw1", "dist-sw2.corp.example"]);
    assert_eq!((doc.links.len(), preview.skipped), (3, 0));

    let sw = named(&doc, "dist-sw2.corp.example");
    // The management address wins over the entry address.
    assert_eq!(sw.management_ip.as_deref(), Some("10.0.99.2"));
    assert_eq!(sw.model.as_deref(), Some("WS-C3850-48P"));
    assert_eq!(sw.vendor.as_deref(), Some("Cisco"));
    // It says router and switch, and a Catalyst that does both is a switch.
    assert_eq!(sw.device_type, DeviceType::Switch);
    let notes = sw.notes.as_deref().unwrap();
    assert!(notes.contains("CDP") && notes.contains("Catalyst L3 Switch"), "{notes}");

    assert_eq!(named(&doc, "SEP001122334455").device_type, DeviceType::IpPhone);
    assert_eq!(named(&doc, "ap-lobby").device_type, DeviceType::AccessPoint);
    assert_eq!(named(&doc, "core-sw1").device_type, DeviceType::Switch);
}

#[test]
fn links_end_on_real_ports() {
    let (doc, _) = import(CDP_DETAIL_IOS, &empty());
    let core = named(&doc, "core-sw1");
    let sw = named(&doc, "dist-sw2.corp.example");
    assert_eq!(port_names(core), ["Gi1/0/1", "Gi1/0/5", "Gi1/0/7"]);
    let link = doc.links.iter().find(|l| l.target_id == sw.id).unwrap();
    assert_eq!(link.source_id, core.id);
    assert_eq!(link.source_iface_id, Some(port(core, "Gi1/0/1").id.clone()));
    assert_eq!(link.target_iface_id, Some(port(sw, "Gi1/0/24").id.clone()));
    assert_eq!(link.inferred, None);
}

#[test]
fn the_speaker_sits_above_its_neighbours() {
    let (doc, _) = import(CDP_DETAIL_IOS, &empty());
    let core = named(&doc, "core-sw1");
    assert!(doc.devices.iter().filter(|d| d.id != core.id).all(|d| d.y > core.y));
    let (triangle, _) = import(TRIANGLE, &empty());
    assert!(triangle.devices.iter().all(|d| d.y == 80.));
}

#[test]
fn nxos_cdp_blocks_are_read() {
    let (doc, _) = import(CDP_DETAIL_NXOS, &empty());
    assert_eq!(names(&doc), ["leaf1", "spine2"]);
    let spine = named(&doc, "spine2");
    assert_eq!(spine.management_ip.as_deref(), Some("10.1.99.2"));
    assert_eq!(spine.model.as_deref(), Some("N9K-C9336C-FX2"));
    assert_eq!(links(&doc), ["leaf1:Eth1/49 - spine2:Eth1/1"]);
}

#[test]
fn terminal_noise_does_not_get_in_the_way() {
    let noisy = format!(
        "*** Authorized access only ***\r\nLast login: Mon Jan  1 00:00:00\r\n{}",
        CDP_DETAIL_IOS
            .replace('\n', "   \r\n")
            .replace("Device ID: ap-lobby", " --More-- \u{8}\u{8}Device ID: ap-lobby")
    );
    let (doc, preview) = import(&noisy, &empty());
    assert_eq!((doc.devices.len(), doc.links.len(), preview.skipped), (4, 3, 0));
}

#[test]
fn cdp_tables_are_read_with_wrapped_names_and_two_word_ports() {
    let (doc, preview) = import(CDP_BRIEF_IOS, &empty());
    assert_eq!(
        links(&doc),
        [
            "SEP001122334455:Port 1 - core-sw1:Gi1/0/5",
            "ap-lobby:Gi0 - core-sw1:Gi1/0/7",
            "core-sw1:Gi1/0/1 - dist-sw2.corp.example:Gi1/0/24",
            "core-sw1:Gi1/0/2 - dist-sw3:Gi1/0/24",
        ]
    );
    assert_eq!(preview.skipped, 0);
    assert_eq!(named(&doc, "dist-sw3").device_type, DeviceType::Switch);
    assert_eq!(named(&doc, "SEP001122334455").device_type, DeviceType::IpPhone);
    assert_eq!(named(&doc, "ap-lobby").device_type, DeviceType::AccessPoint);
}

#[test]
fn table_rows_that_cannot_be_read_are_counted() {
    let bad = CDP_BRIEF_IOS.replace("Gig 1/0/2         131", "Gig 1/0/2         abc");
    let (_, preview) = import(&bad, &empty());
    assert_eq!(preview.skipped, 1);
    assert!(said(&preview, "1 line does not look like a neighbour entry"));
}

#[test]
fn lldp_is_read_from_every_platform() {
    let (doc, _) = import(LLDP_DETAIL_IOS, &empty());
    assert_eq!(
        links(&doc),
        ["core-sw1:Gi1/0/1 - dist-sw2.corp.example:Gi1/0/24", "core-sw1:Gi1/0/9 - linux-box:eth0"]
    );
    let sw = named(&doc, "dist-sw2.corp.example");
    assert_eq!((sw.management_ip.as_deref(), &sw.device_type), (Some("10.0.99.2"), &DeviceType::Switch));
    // A station that describes itself as Linux.
    assert_eq!(named(&doc, "linux-box").device_type, DeviceType::Server);

    let (doc, _) = import(LLDP_DETAIL_NXOS, &empty());
    assert_eq!(links(&doc), ["leaf1:Eth1/49 - spine2:Eth1/1"]);
    assert_eq!(named(&doc, "spine2").management_ip.as_deref(), Some("10.1.99.2"));

    let (doc, _) = import(LLDPCTL, &empty());
    assert_eq!(links(&doc), ["linuxhost:eth0 - sw-access-1:Eth12", "linuxhost:eth1 - sw-access-2:Eth12"]);
    let sw = named(&doc, "sw-access-1");
    assert_eq!((sw.vendor.as_deref(), sw.management_ip.as_deref()), (Some("Arista"), Some("10.0.0.9")));
    assert_eq!(sw.device_type, DeviceType::Switch);

    let (doc, _) = import(LLDP_ARISTA, &empty());
    assert_eq!(links(&doc), ["edge-1:Eth1 - edge-2:Eth2"]);
    assert_eq!(named(&doc, "edge-2").management_ip.as_deref(), Some("10.9.9.2"));

    let (doc, preview) = import(LLDP_BRIEF, &empty());
    assert_eq!(doc.links.len(), 4);
    assert_eq!(named(&doc, "ap-floor2").device_type, DeviceType::AccessPoint);
    assert_eq!(named(&doc, "phone-1").device_type, DeviceType::IpPhone);
    assert_eq!(preview.skipped, 0);
}

#[test]
fn arp_hosts_hang_off_the_speaker_by_inferred_links() {
    let (doc, preview) = import(ARP_CISCO, &empty());
    assert_eq!(names(&doc), ["10.0.10.20", "10.0.10.21", "core-sw1"]);
    let host = named(&doc, "10.0.10.20");
    assert_eq!(host.device_type, DeviceType::Generic);
    assert_eq!(host.management_ip.as_deref(), Some("10.0.10.20"));
    assert_eq!(host.notes.as_deref(), Some("MAC aa:bb:cc:dd:00:20, seen on Vlan10"));
    assert!(doc.links.iter().all(|l| l.inferred == Some(true)));
    // Its own address, listed with an age of "-", is not a host.
    assert_eq!(named(&doc, "core-sw1").management_ip.as_deref(), Some("10.0.10.1"));
    assert_eq!(preview.skipped, 3);
    assert!(said(&preview, "marked inferred"));
    assert!(said(&preview, "3 ARP entries are incomplete"));
}

#[test]
fn arp_tables_of_every_system_are_read() {
    for (text, expected, skipped) in [
        (ARP_NXOS, vec!["10.2.0.5", "10.2.0.6", "n9k"], 0),
        (ARP_IP_NEIGH, vec!["10.0.0.1", "10.0.0.5", "edge"], 2),
        (ARP_LINUX, vec!["10.0.0.5", "box", "gateway"], 1),
        (ARP_LINUX_N, vec!["10.0.0.1", "10.0.0.5", "host"], 0),
        (ARP_WINDOWS, vec!["192.168.1.1", "192.168.1.20", "This device"], 4),
        (ARP_MACOS, vec!["192.168.0.1", "This device", "nas.example"], 3),
    ] {
        let (doc, preview) = import(text, &empty());
        assert_eq!(names(&doc), expected);
        assert_eq!(preview.skipped, skipped, "{expected:?}");
    }
    let (doc, _) = import(ARP_NXOS, &empty());
    assert_eq!(named(&doc, "10.2.0.5").notes.as_deref(), Some("MAC aa:bb:cc:00:00:05, seen on Vlan20"));
    let (doc, _) = import(ARP_LINUX_N, &empty());
    assert_eq!(named(&doc, "10.0.0.5").notes.as_deref(), Some("MAC aa:bb:cc:dd:ee:05, seen on eth0"));
    let (doc, _) = import(ARP_WINDOWS, &empty());
    let host = named(&doc, "192.168.1.20");
    assert_eq!(host.notes.as_deref(), Some("MAC aa:bb:cc:dd:ee:20, seen on interface 192.168.1.10"));
    let (doc, _) = import(ARP_MACOS, &empty());
    assert_eq!(named(&doc, "192.168.0.1").notes.as_deref(), Some("MAC a0:0b:0c:0d:0e:0f, seen on en0"));
}

#[test]
fn an_arp_host_that_cdp_also_saw_is_one_device_with_one_link() {
    let paste = format!(
        "{CDP_DETAIL_IOS}\ncore-sw1#show ip arp\nInternet  10.0.99.2   3   0011.2233.4402  ARPA   Vlan1\nInternet  10.0.99.50   3   aabb.ccdd.0050  ARPA   Vlan1\n"
    );
    let (doc, _) = import(&paste, &empty());
    assert_eq!(doc.devices.len(), 5);
    let sw = named(&doc, "dist-sw2.corp.example");
    assert!(sw.notes.as_deref().unwrap().contains("MAC 00:11:22:33:44:02, seen on Vlan1"));
    let to_switch: Vec<_> = doc.links.iter().filter(|l| l.touches(&sw.id)).collect();
    assert_eq!(to_switch.len(), 1);
    assert_eq!(to_switch[0].inferred, None);
}

#[test]
fn a_neighbour_of_one_device_can_be_a_host_of_another() {
    let paste = "sw1#show cdp neighbors detail
-------------------------
Device ID: sw2
IP address: 10.0.0.2
Platform: cisco WS-C2960X,  Capabilities: Switch IGMP
Interface: GigabitEthernet1/0/1,  Port ID (outgoing port): GigabitEthernet1/0/1
sw3#show ip arp
Internet  10.0.0.2   3   aabb.ccdd.0002  ARPA   Vlan1
";
    let (doc, _) = import(paste, &empty());
    assert_eq!(names(&doc), ["sw1", "sw2", "sw3"]);
    let sw3 = named(&doc, "sw3");
    assert!(doc.links.iter().any(|l| l.inferred == Some(true) && l.source_id == sw3.id));
}

fn neighbour(name: &str, n: usize) -> String {
    format!(
        "-------------------------\nDevice ID: {name}\nPlatform: cisco WS-C2960X,  Capabilities: Switch IGMP\nInterface: GigabitEthernet1/0/{n},  Port ID (outgoing port): GigabitEthernet1/0/{n}\n"
    )
}

#[test]
fn every_spelling_of_a_name_is_one_device() {
    let paste = format!(
        "sw9#show cdp neighbors detail\n{}{}{}",
        neighbour("SW1.corp.example", 1),
        neighbour("sw1(FOC1234ABCD)", 2),
        neighbour("sw1", 3)
    );
    let (doc, _) = import(&paste, &empty());
    assert_eq!(names(&doc), ["sw1", "sw9"]);
    assert_eq!(doc.links.len(), 3);
}

#[test]
fn the_same_short_name_in_two_domains_is_two_devices() {
    let paste = format!(
        "sw9#show cdp neighbors detail\n{}{}",
        neighbour("core.east.example", 1),
        neighbour("core.west.example", 2)
    );
    let (doc, _) = import(&paste, &empty());
    assert_eq!(names(&doc), ["core.east.example", "core.west.example", "sw9"]);
}

#[test]
fn a_link_reported_from_both_ends_is_drawn_once() {
    for paste in [TRIANGLE.to_owned(), format!("{TRIANGLE}\n{TRIANGLE}")] {
        let (doc, _) = import(&paste, &empty());
        assert_eq!(names(&doc), ["sw1", "sw2", "sw3"]);
        assert_eq!(
            links(&doc),
            ["sw1:Gi1/0/1 - sw2:Gi1/0/1", "sw1:Gi1/0/2 - sw3:Gi1/0/1", "sw2:Gi1/0/2 - sw3:Gi1/0/2"]
        );
    }
}

#[test]
fn a_port_has_one_entry_however_it_is_spelled() {
    let paste = "sw1#show cdp neighbors detail
-------------------------
Device ID: sw2
Interface: GigabitEthernet1/0/1,  Port ID (outgoing port): TenGigabitEthernet1/1/1
sw1#show cdp neighbors
Device ID        Local Intrfce     Holdtme    Capability  Platform  Port ID
sw2              Gig 1/0/1         150             S I  WS-C2960X Ten 1/1/1
sw1#show lldp neighbors
Device ID           Local Intf     Hold-time  Capability      Port ID
sw2                 Gi1/0/1        120        B               Te1/1/1
";
    let (doc, _) = import(paste, &empty());
    assert_eq!(doc.links.len(), 1);
    assert_eq!(port_names(named(&doc, "sw1")), ["Gi1/0/1"]);
    assert_eq!(port_names(named(&doc, "sw2")), ["Te1/1/1"]);
}

#[test]
fn output_without_a_prompt_says_so() {
    let body = CDP_BRIEF_IOS.split_once('\n').unwrap().1;
    let (doc, preview) = import(body, &empty());
    assert!(names(&doc).contains(&"This device"));
    assert!(said(&preview, "no prompt line"));
}

#[test]
fn platform_and_capabilities_decide_the_type() {
    for (platform, can, kind, vendor) in [
        ("cisco ISR4331/K9", "Router Source-Route-Bridge", DeviceType::Router, Some("Cisco")),
        ("cisco ISR4331/K9", "Router Switch IGMP", DeviceType::Router, Some("Cisco")),
        ("cisco ASA5516", "Router", DeviceType::Firewall, Some("Cisco")),
        ("cisco WS-C2960X-24TS", "Switch IGMP", DeviceType::Switch, Some("Cisco")),
        ("AIR-CAP3702I-E-K9", "Trans-Bridge", DeviceType::AccessPoint, Some("Cisco")),
        ("Cisco IP Phone 8841", "Host Phone", DeviceType::IpPhone, Some("Cisco")),
        ("VMware ESXi", "Host", DeviceType::Server, None),
        ("LaserJet", "Host", DeviceType::EndUser, None),
        ("MikroTik RouterOS", "Router", DeviceType::Router, Some("MikroTik")),
    ] {
        let paste = format!(
            "r1#show cdp neighbors detail\n-------------------------\nDevice ID: peer1\nPlatform: {platform},  Capabilities: {can}\nInterface: Gi0/0,  Port ID (outgoing port): Gi0/1\n"
        );
        let (doc, _) = import(&paste, &empty());
        let peer = named(&doc, "peer1");
        assert_eq!((&peer.device_type, peer.vendor.as_deref()), (&kind, vendor), "{platform}");
    }
}

#[test]
fn each_command_is_recognised() {
    for (text, command) in [
        (CDP_DETAIL_IOS, Command::CdpDetail),
        (CDP_DETAIL_NXOS, Command::CdpDetail),
        (CDP_BRIEF_IOS, Command::CdpBrief),
        (LLDP_DETAIL_IOS, Command::LldpDetail),
        (LLDP_DETAIL_NXOS, Command::LldpDetail),
        (LLDPCTL, Command::LldpDetail),
        (LLDP_ARISTA, Command::LldpDetail),
        (LLDP_BRIEF, Command::LldpBrief),
        (ARP_CISCO, Command::Arp),
        (ARP_IP_NEIGH, Command::Arp),
        (ARP_LINUX, Command::Arp),
        (ARP_WINDOWS, Command::Arp),
        (ARP_MACOS, Command::Arp),
        (IOS_STATUS, Command::InterfaceStatus),
        (IOS_VLAN, Command::Vlans),
        (IOS_IP, Command::IpBrief),
        (IOS_MAC, Command::MacTable),
        (INVENTORY, Command::Inventory),
        (IOS_VERSION, Command::Version),
        (CONFIG, Command::Config),
    ] {
        assert_eq!(detect_commands(text), [command], "{text}");
    }
    let mixed = detect_commands(&format!("{CDP_DETAIL_IOS}\n{LLDP_BRIEF}\n{ARP_CISCO}"));
    assert_eq!(mixed, [Command::CdpDetail, Command::LldpBrief, Command::Arp]);
}

#[test]
fn ordinary_text_is_not_taken_for_command_output() {
    for text in [
        "Please check the ARP table on 10.0.0.1 and the CDP neighbours on the core switch.",
        "10.0.0.1\n10.0.0.2\n10.0.0.3\n",
        "Device ID: 42\nStatus: ok\n",
        "The quick brown fox jumps.\nNothing to see here > really # nothing",
        "Our interface is great.\nThe name is up to you\nvlan things\n10 20 30",
    ] {
        assert_eq!(detect_commands(text), [], "{text}");
        assert_eq!(read_text(text, &empty()).unwrap_err(), ImportError::Unrecognised, "{text}");
    }
}

#[test]
fn an_entry_without_a_name_is_counted() {
    let paste = "sw1#show cdp neighbors detail\n-------------------------\nDevice ID: \nInterface: Gi0/1,  Port ID (outgoing port): Gi0/2\n";
    let (doc, preview) = import(paste, &empty());
    assert_eq!((doc.devices.len(), preview.skipped), (0, 1));
}

#[test]
fn counts_are_capped_and_the_cap_is_named() {
    let mut paste = "hub#show cdp neighbors detail\n".to_owned();
    for i in 0..limits::MAX_NEIGHBOURS + 500 {
        paste += &format!("-----\nDevice ID: n{i}\nInterface: Gi1/0/1,  Port ID (outgoing port): Gi0/0\n");
    }
    let (doc, preview) = import(&paste, &empty());
    assert_eq!(doc.devices.len(), limits::MAX_NEIGHBOURS);
    assert!(said(&preview, "first 5,000 devices"));

    let mut paste = "core#show ip arp\n".to_owned();
    for i in 0..limits::MAX_ARP_HOSTS + 200 {
        paste += &format!(
            "Internet  10.{}.{}.7   4  aabb.cc00.{:04x}  ARPA  Vlan1\n",
            i / 250 + 1,
            i % 250,
            i + 1
        );
    }
    let (doc, preview) = import(&paste, &empty());
    assert_eq!(doc.devices.len(), limits::MAX_ARP_HOSTS + 1);
    assert!(said(&preview, "first 1,000 hosts"));
    assert!(said(&preview, "200 more were left out"));
}

#[test]
fn names_are_clamped() {
    let paste = format!("sw1#show cdp neighbors detail\n{}", neighbour(&"a".repeat(3000), 1));
    let (doc, _) = import(&paste, &empty());
    assert!(doc.devices.iter().all(|d| d.name.chars().count() <= limits::MAX_NAME));
}
