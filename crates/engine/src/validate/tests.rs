use nexmap_model::*;

use super::*;
use crate::{
    issue::Severity,
    testing::{Design, names, port},
};

fn codes(design: &Design) -> Vec<Code> {
    validate(&design.0).iter().map(|issue| issue.code).collect()
}

fn find(design: &Design, code: Code) -> Issue {
    let issues = validate(&design.0);
    issues.iter().find(|i| i.code == code).unwrap_or_else(|| panic!("no {code:?} in {issues:?}")).clone()
}

/// Two linked routers with these addresses.
fn addressed(a: &str, b: &str) -> Design {
    Design::new()
        .device(DeviceType::Router, "a", |d| d.management_ip = Some(a.into()))
        .device(DeviceType::Router, "b", |d| d.management_ip = Some(b.into()))
        .link("a", "b")
}

#[test]
fn a_sound_design_has_no_findings() {
    assert_eq!(validate(&addressed("10.0.0.1", "10.0.0.2").0), []);
    assert_eq!(validate(&Document::new("Empty")), []);
}

#[test]
fn findings_are_sorted_most_serious_first() {
    let design = Design::new()
        .device(DeviceType::Router, "a", |d| (d.name, d.management_ip) = ("".into(), Some("nope".into())))
        .device(DeviceType::Router, "b", |_| {});
    assert_eq!(
        validate(&design.0).iter().map(Issue::severity).collect::<Vec<_>>(),
        [Severity::Error, Severity::Warning, Severity::Info, Severity::Info]
    );
}

#[test]
fn an_address_used_twice_is_found_in_any_spelling() {
    for (a, b, canonical) in [
        ("10.0.0.1", "10.0.0.1/24", "10.0.0.1"),
        ("2001:db8::1", "2001:0DB8:0:0:0:0:0:1", "2001:db8::1"),
        ("::ffff:192.0.2.1", "::ffff:c000:201", "::ffff:192.0.2.1"),
    ] {
        let issue = find(&addressed(a, b), Code::DuplicateIp);
        assert_eq!(names(&issue.objects), ["a", "b"]);
        assert_eq!(issue.address.as_deref(), Some(canonical));
        assert_eq!(issue.message, format!("{canonical} is used in 2 places."));
    }
    assert_eq!(codes(&addressed("192.0.2.1", "::ffff:192.0.2.1")), []);
}

#[test]
fn port_addresses_are_checked_like_device_addresses() {
    let with_port = |ip: &str| {
        addressed("10.0.0.1", "10.0.0.2")
            .device(DeviceType::Switch, "s", |d| {
                d.interfaces = vec![Interface { ip: Some(ip.into()), ..port("p", None) }]
            })
            .link("a", "s")
            .subnet("10.0.0.0/24", "LAN", |s| s.gateway = Some("10.0.0.1".into()))
    };
    assert_eq!(codes(&with_port("10.0.0.3")), []);
    assert_eq!(names(&find(&with_port("10.0.0.1"), Code::DuplicateIp).objects), ["a", "s"]);
    assert_eq!(codes(&with_port("10.0.0.999")), [Code::InvalidIp]);
    assert_eq!(codes(&with_port("192.168.9.9")), [Code::IpOutsideSubnet]);
}

#[test]
fn mistyped_addresses_are_errors() {
    for (ip, want) in [
        ("999.1.1.1", vec![Code::InvalidIp]),
        ("1:2", vec![Code::InvalidIp]),
        ("10.0.0.0/33", vec![Code::InvalidCidr]),
        ("2001:db8::1/129", vec![Code::InvalidCidr]),
        ("2001:db8::1/128", vec![]),
        ("  ", vec![]),
    ] {
        assert_eq!(codes(&addressed(ip, "10.9.9.9")), want, "{ip}");
    }
}

#[test]
fn addresses_are_only_placed_once_there_is_a_plan() {
    let design = addressed("172.31.255.255", "172.32.0.0");
    assert_eq!(codes(&design), []);
    let design = design.subnet("172.16.0.0/12", "Private", |s| s.gateway = Some("172.16.0.1".into()));
    assert_eq!(names(&find(&design, Code::IpOutsideSubnet).objects), ["b"]);
}

fn gateway(cidr: &str, gateway: &str) -> Vec<(Code, String)> {
    let design = Design::new().subnet(cidr, "s", |s| s.gateway = Some(gateway.into()));
    validate(&design.0).into_iter().map(|i| (i.code, i.message)).collect()
}

#[test]
fn a_gateway_must_be_a_usable_address_of_its_subnet() {
    for (cidr, ip) in [
        ("10.0.0.0/24", "10.0.0.254"),
        ("10.0.0.0/24", "10.0.0.1/24"),
        ("10.0.0.0/31", "10.0.0.0"),
        ("10.0.0.7/32", "10.0.0.7"),
        ("10.0.0.5/24", "10.0.0.1"),
    ] {
        assert_eq!(gateway(cidr, ip), [], "{cidr} {ip}");
    }
    let advice = "Use an address from 10.0.0.1 to 10.0.0.254.";
    let range = "10.0.0.0/24";
    assert_eq!(gateway(range, " "), [(Code::SubnetNoGateway, "Subnet 10.0.0.0/24 has no gateway.".into())]);
    assert_eq!(
        gateway(range, "2001:db8::1"),
        [(
            Code::GatewayInvalid,
            format!("Gateway “2001:db8::1” of 10.0.0.0/24 is not an IPv4 address. {advice}")
        )]
    );
    assert_eq!(
        gateway(range, "192.0.2.1"),
        [(Code::GatewayOutside, format!("Gateway 192.0.2.1 is outside 10.0.0.0/24. {advice}"))]
    );
    assert_eq!(
        gateway(range, "10.0.0.255"),
        [(
            Code::GatewayUnusable,
            format!("Gateway 10.0.0.255 is the broadcast address of 10.0.0.0/24. {advice}")
        )]
    );
    assert_eq!(
        gateway("10.0.0.7/32", "10.0.0.8")[0].1,
        "Gateway 10.0.0.8 is outside 10.0.0.7/32. Use 10.0.0.7."
    );
    assert_eq!(gateway("10.0.0.0/33", "router")[0].0, Code::InvalidSubnet);
    assert_eq!(gateway("2001:db8::/64", "")[0].0, Code::Ipv6Subnet);
    assert_eq!(gateway("1:2/64", "")[0].0, Code::InvalidSubnet);
}

#[test]
fn every_overlapping_pair_is_found_in_plan_order() {
    let mut seed = 7u32;
    let mut random = |below: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 12) % below
    };
    for _ in 0..50 {
        let cidrs: Vec<String> = (0..40)
            .map(|_| {
                let prefix = [0, 8, 16, 22, 24, 26, 30, 32][random(8) as usize];
                format!("10.{}.{}.{}/{prefix}", random(4), random(8), random(4) * 64)
            })
            .collect();
        let design = cidrs
            .iter()
            .enumerate()
            .fold(Design::new(), |design, (i, cidr)| design.subnet(cidr, &format!("{i:02}"), |_| {}));
        let mut want = Vec::new();
        for (i, a) in cidrs.iter().enumerate() {
            for (j, b) in cidrs.iter().enumerate().skip(i + 1) {
                if Cidr::parse(a).unwrap().overlaps(&Cidr::parse(b).unwrap()) {
                    want.push(format!("{i:02} {j:02}"));
                }
            }
        }
        let issues = validate(&design.0);
        let found =
            issues.iter().filter(|i| i.code == Code::OverlappingSubnet).map(|i| names(&i.objects).join(" "));
        assert_eq!(found.collect::<Vec<_>>(), want);
    }
}

#[test]
fn a_flood_of_overlaps_is_cut_short_and_says_so() {
    let mut design = Design::new();
    for i in 0..5_000 {
        design.0.subnets.insert(Subnet { id: format!("s{i}").into(), ..Subnet::new("10.0.0.0/8") });
        design.0.devices.insert(Device {
            id: format!("d{i}").into(),
            rack_id: Some("r".into()),
            ru: Some(1),
            ru_span: Some(i32::MAX),
            ..Device::new(DeviceType::Server, 0., 0., "l".into())
        });
    }
    design.0.racks.insert(Rack { id: "r".into(), ..Rack::new("R", 42) });
    let issues = validate(&design.0);
    let count = |code| issues.iter().filter(|i| i.code == code).count();
    assert_eq!(
        (count(Code::OverlappingSubnet), count(Code::RackCollision), count(Code::MoreFindings)),
        (1000, 1000, 2)
    );
}

#[test]
fn vlan_numbers_are_unique_and_in_range() {
    let mut design = Design::new();
    for (id, number) in [("a", 10), ("b", 10), ("c", 0), ("d", 4094), ("e", 4095)] {
        design.0.vlans.insert(Vlan { id: id.into(), ..Vlan::new(number, "x") });
    }
    assert_eq!(codes(&design), [Code::VlanRange, Code::VlanRange, Code::DuplicateVlan]);
    assert_eq!(names(&find(&design, Code::DuplicateVlan).objects), ["a", "b"]);
}

#[test]
fn links_are_checked_for_ends_vlans_and_ports() {
    let base = || {
        Design::switches(&["a", "b", "c"])
            .device(DeviceType::Switch, "s", |d| d.interfaces = vec![port("Gi0/1", None)])
            .links(&[("a", "b"), ("b", "c"), ("c", "s")])
    };
    assert_eq!(codes(&base()), []);

    let issue = find(&base().link("a", "gone"), Code::MissingEndpoint);
    assert_eq!(issue.message, "A link on a is not connected to a device at its second end.");

    let trunk = base().link_with("a", "c", |l| (l.mode, l.vlan) = (Some(LinkMode::Trunk), Some(" ".into())));
    assert_eq!(
        find(&trunk, Code::TrunkWithoutVlans).message,
        "The link from a to c is a trunk but does not say which VLANs it carries."
    );
    let mut told = base().link_with("s", "a", |l| {
        (l.mode, l.source_iface_id) = (Some(LinkMode::Trunk), Some("Gi0/1".into()));
    });
    assert!(codes(&told).contains(&Code::TrunkWithoutVlans));
    told.0.devices.update("s", |s| s.interfaces[0].tagged_vlans = vec![10, 50]);
    assert_eq!(codes(&told), [], "its port says it");
    let access =
        base().link_with("a", "c", |l| (l.mode, l.vlan) = (Some(LinkMode::Access), Some("10,20".into())));
    assert_eq!(codes(&access), [Code::AccessWithSeveralVlans]);
    let one = base().link_with("a", "c", |l| (l.mode, l.vlan) = (Some(LinkMode::Access), Some("10,".into())));
    assert_eq!(codes(&one), []);

    let removed = base().link_with("s", "a", |l| l.source_iface_id = Some("ghost".into()));
    assert_eq!(names(&find(&removed, Code::MissingPort).objects), ["s-a", "s"]);
    let twice = ["a", "b"]
        .iter()
        .fold(base(), |design, end| design.link_with("s", end, |l| l.source_iface_id = Some("Gi0/1".into())));
    assert_eq!(
        find(&twice, Code::OverloadedPort).message,
        "2 links use the port s Gi0/1. A port usually has one."
    );
}

#[test]
fn ports_that_cannot_be_joined_are_reported_for_links_and_cables() {
    let named = |name: &str| crate::testing::port(name, None);
    let design = Design::switches(&["sw"])
        .device(DeviceType::Ups, "ups", |d| d.interfaces = vec![named("C13-1"), named("Mgmt")])
        .device(DeviceType::Server, "srv", |d| d.interfaces = vec![named("PSU-A"), named("eth0")]);
    let mut design = Design({
        let mut document = design.0;
        document.devices.update("sw", |d| d.interfaces = vec![named("Gi1/0/1"), named("Gi1/0/2")]);
        document
    });
    let misfits = |design: &Design| {
        let found = validate(&design.0).into_iter().filter(|i| i.code == Code::PortMisfit);
        found.map(|i| (i.message, i.objects[0].to_string())).collect::<Vec<_>>()
    };
    // A UPS has a management port, and that may be on the diagram.
    design = design
        .link_with("ups", "sw", |l| {
            (l.source_iface_id, l.target_iface_id) = (Some("Mgmt".into()), Some("Gi1/0/1".into()));
        })
        .cable(("ups", "C13-1"), ("srv", "PSU-A"))
        .cable(("srv", "eth0"), ("sw", "Gi1/0/2"));
    assert_eq!(misfits(&design), []);
    let design = design
        .link_with("srv", "sw", |l| {
            (l.source_interface, l.target_interface) = (Some("PSU-A".into()), Some("Gi1/0/1".into()));
        })
        .cable(("ups", "C13-1"), ("sw", "Gi1/0/2"));
    let found = misfits(&design);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(
        found[0].0,
        "The link from srv to sw joins ports that do not fit. PSU-A is a power inlet. It takes a power cord, \
         not a network cable. Join it to a power outlet."
    );
    assert!(found[1].0.starts_with("The rack cable from ups to sw joins ports that do not fit. C13-1"));
}

#[test]
fn ports_of_very_large_devices_are_found_too() {
    let many: Vec<_> = (0..500).map(|i| port(&format!("p{i}"), None)).collect();
    let design = Design::switches(&["a"])
        .device(DeviceType::Switch, "big", |d| d.interfaces = many)
        .link_with("big", "a", |l| l.source_iface_id = Some("p499".into()));
    assert_eq!(codes(&design), []);
}

#[test]
fn names_are_present_and_unique_in_any_case() {
    let design = Design::new()
        .device(DeviceType::Switch, "1", |d| d.name = "Core".into())
        .device(DeviceType::Switch, "2", |d| d.name = " core ".into())
        .device(DeviceType::Switch, "3", |d| d.name = " ".into())
        .links(&[("1", "2"), ("2", "3")]);
    assert_eq!(codes(&design), [Code::UnnamedDevice, Code::DuplicateName]);
    assert_eq!(find(&design, Code::DuplicateName).message, "2 devices are called “Core”.");
}

#[test]
fn unlinked_devices_are_told_apart() {
    let in_rack = |d: &mut Device| d.rack_id = Some("gone".into());
    let design = Design::switches(&["a", "b", "lonely", "tor"])
        .link("a", "b")
        .cable(("tor", "x"), ("elsewhere", "y"))
        .device(DeviceType::Ups, "pdu", in_rack)
        .device(DeviceType::Generic, "blank", in_rack)
        .device(DeviceType::Switch, "parked", |d| (d.x, d.y) = (-9999., -9999.));
    let issues = validate(&design.0);
    let told: Vec<_> = issues.iter().map(|i| (i.code, i.message.as_str())).collect();
    assert_eq!(
        told,
        [
            (Code::DisconnectedDevice, "lonely has no links."),
            (
                Code::CabledNotDrawn,
                "tor has a cable, but no link on the diagram. “Add rack gear to the diagram” draws it. Where no link belongs there, set Belongs to the rack."
            ),
        ]
    );
    assert_eq!(codes(&Design::switches(&["only"])), []);

    // Many are one finding, as one press settles them.
    let many = ["p1", "p2", "p3"]
        .iter()
        .fold(Design::switches(&["a", "b", "p1", "p2", "p3"]).link("a", "b"), |d, p| {
            d.cable((p, "x"), ("a", "y"))
        });
    let all = find(&many, Code::CabledNotDrawn);
    assert_eq!(names(&all.objects), ["p1", "p2", "p3"]);
    assert!(all.message.starts_with("p1 and 2 more devices have a cable, but no link on the diagram."));
}

/// Id, type, lowest unit, units, face and depth.
type Racked = (&'static str, DeviceType, i32, i32, Face, Option<f64>);

fn rack(depth_mm: Option<f64>, devices: &[Racked]) -> Vec<(Code, Vec<String>)> {
    let mut design = Design::new();
    design.0.racks.insert(Rack { id: "r".into(), depth_mm, ..Rack::new("R1", 42) });
    for (id, kind, ru, span, side, depth) in devices {
        design = design.device(kind.clone(), id, |d| {
            (d.rack_id, d.ru, d.ru_span) = (Some("r".into()), Some(*ru), Some(*span));
            (d.side, d.depth_mm) = (Some(side.clone()), *depth);
            d.topology_role = Some(TopologyRole::PhysicalOnly);
        });
    }
    let issues = validate(&design.0).into_iter();
    issues.map(|i| (i.code, i.objects.iter().map(Id::to_string).collect())).collect()
}

#[test]
fn racked_devices_must_fit_and_not_overlap() {
    use DeviceType::{PatchPanel, Server};
    use Face::{Front, Rear};
    let ids = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert_eq!(
        rack(
            None,
            &[
                ("a", Server, 1, 2, Front, None),
                ("b", Server, 2, 1, Front, None),
                ("c", Server, 41, 4, Front, None)
            ]
        ),
        [(Code::RackCollision, ids(&["a", "b"])), (Code::RackOverflow, ids(&["c"]))]
    );
    // Found although a short device sits between the two in order.
    assert_eq!(
        rack(
            None,
            &[
                ("tall", Server, 1, 9, Front, None),
                ("s", PatchPanel, 2, 1, Rear, None),
                ("top", Server, 9, 1, Front, None)
            ]
        ),
        [(Code::RackCollision, ids(&["tall", "top"]))]
    );
    assert_eq!(
        rack(Some(800.), &[("a", Server, 1, 1, Front, Some(900.)), ("b", Server, 0, 1, Front, None)]),
        [(Code::RackTooDeep, ids(&["a"])), (Code::RackOverflow, ids(&["b"]))]
    );
    assert_eq!(
        rack(
            Some(800.),
            &[("a", Server, 5, 1, Front, Some(700.)), ("p", PatchPanel, 5, 1, Rear, Some(200.))]
        ),
        [(Code::RackDepthClash, ids(&["a", "p"]))]
    );
}

#[test]
fn a_panel_holds_48_ports_in_each_unit() {
    let panel = |ports: usize, units| {
        let ports = (0..ports).map(|i| port(&i.to_string(), None)).collect();
        codes(
            &Design::new()
                .device(DeviceType::PatchPanel, "p", |d| (d.interfaces, d.ru_span) = (ports, units)),
        )
    };
    assert_eq!(panel(48, None), []);
    assert_eq!(panel(49, Some(1)), [Code::PanelOverCapacity]);
    assert_eq!(panel(96, Some(2)), []);
}

#[test]
fn pass_through_ports_must_name_each_other() {
    let panel = |pairs: &[(&str, &str)]| {
        let ports =
            pairs.iter().map(|(id, to)| Interface { through_to: Some((*to).into()), ..port(id, None) });
        let mut ports: Vec<_> = ports.collect();
        ports.push(port("plain", None));
        Design::new().device(DeviceType::PatchPanel, "p", |d| d.interfaces = ports).device(
            DeviceType::PatchPanel,
            "q",
            |d| d.interfaces = vec![port("other", None)],
        )
    };
    let found = |pairs: &[(&str, &str)]| codes(&panel(pairs));
    assert_eq!(found(&[("f", "r"), ("r", "f")]), []);
    assert_eq!(found(&[("f", "f")]), [Code::CouplingSelf]);
    assert_eq!(found(&[("f", "ghost")]), [Code::CouplingMissing]);
    assert_eq!(found(&[("f", "other")]), [Code::CouplingCrossDevice]);
    assert_eq!(found(&[("f", "plain")]), [Code::CouplingOneSided]);
    assert_eq!(found(&[("z", "f"), ("f", "r"), ("r", "f")]), [Code::CouplingOneSided]);
    assert_eq!(found(&[("a", "b"), ("b", "c"), ("c", "a")]).len(), 3);
}

#[test]
fn location_trees_are_checked_without_getting_lost_in_loops() {
    let mut design = Design::new().device(DeviceType::Switch, "d", |d| d.location_id = Some("gone".into()));
    let mut place = |id: &str, name: &str, kind, parent: Option<&str>| {
        let parent_id = parent.map(Id::from);
        design.0.locations.insert(Location { id: id.into(), parent_id, ..Location::new(name, kind) });
    };
    place("hq", "HQ", LocationKind::Site, None);
    place("hq2", " hq", LocationKind::Site, None);
    place("room", "Room", LocationKind::Room, Some("hq"));
    place("floor", "Floor", LocationKind::Floor, Some("room"));
    place("lost", "Lost", LocationKind::Row, Some("nowhere"));
    place("tail", "Tail", LocationKind::Row, Some("x"));
    place("x", "X", LocationKind::Room, Some("y"));
    place("y", "Y", LocationKind::Room, Some("x"));
    let issues = validate(&design.0);
    let told: Vec<_> = issues.iter().map(|i| (i.code, names(&i.objects))).collect();
    assert_eq!(
        told,
        [
            (Code::LocationLoop, vec!["x", "y"]),
            (Code::LocationOrphan, vec!["lost"]),
            (Code::LocationDuplicate, vec!["hq", "hq2"]),
            (Code::LocationMissing, vec!["d"]),
            (Code::LocationNesting, vec!["floor", "room"]),
        ]
    );
}

#[test]
fn codes_are_unique() {
    let texts: std::collections::HashSet<_> = Code::ALL.iter().map(|code| code.as_str()).collect();
    assert_eq!(texts.len(), Code::ALL.len());
}
