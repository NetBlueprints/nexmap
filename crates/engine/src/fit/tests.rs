use DeviceType::*;

use super::{Connector::*, *};

fn port(name: &str, kind: &str) -> Interface {
    Interface { kind: (!kind.is_empty()).then(|| kind.into()), ..Interface::new(name) }
}

fn of(kind: DeviceType, name: &str, connector_kind: &str) -> Connector {
    connector(&Device::new(kind, 0., 0., "l".into()), &port(name, connector_kind))
}

fn power(flow: Option<Flow>, size: Option<PowerSize>) -> Connector {
    Power(super::Power { flow, size })
}

const IN: Option<Flow> = Some(Flow::Inlet);
const OUT: Option<Flow> = Some(Flow::Outlet);

#[test]
fn power_is_told_by_its_kind_its_name_and_its_device() {
    let c13 = Some(PowerSize::C13);
    for name in ["PSU-A", "psu1", "PSU 2", "Pwr1", "Power A", "Power supply 2", "PWR-B"] {
        assert_eq!(of(Server, name, ""), power(IN, None), "{name}");
    }
    for name in ["AC IN", "ac-input", "Inlet 1", "Power in"] {
        assert_eq!(of(Switch, name, ""), power(IN, None), "{name}");
    }
    assert_eq!(of(Router, "DC in 48V", ""), power(IN, Some(PowerSize::Dc)));
    assert_eq!(of(Server, "p", "IEC C14"), power(IN, c13));
    assert_eq!(of(Server, "C20-1", ""), power(IN, Some(PowerSize::C19)));
    // Which end of the cord somebody meant is not known.
    assert_eq!(of(Server, "C13", ""), power(None, c13));
    assert_eq!(of(Ups, "C13-1", ""), power(OUT, c13));
    assert_eq!(of(Ups, "C19-1", "C13"), power(OUT, Some(PowerSize::C19)));
    assert_eq!(of(Ups, "Outlet 3", ""), power(OUT, None));
    assert_eq!(of(Ups, "7", ""), power(OUT, None));
    assert_eq!(of(Ups, "Input", "C14"), power(IN, c13));
    assert_eq!(of(Ups, "1", "Schuko"), power(OUT, Some(PowerSize::Wall)));
}

#[test]
fn a_network_port_that_mentions_power_stays_one() {
    for name in ["Power management", "pwr-mgmt", "PoE 1", "Power over Ethernet", "PSU mgmt", "SNMP", "eth0"] {
        for kind in [Server, Switch, Ups] {
            assert!(!of(kind.clone(), name, "").is_power(), "{name} on {kind}");
        }
    }
    // What is recorded decides.
    assert_eq!(of(Server, "PSU-A", "RJ45"), Rj45);
    assert_eq!(of(Ups, "Network", "RJ-45"), Rj45);
    assert_eq!(of(Ups, "Mgmt", ""), Network { fast: false });
    // A place in a grid.
    let mut switch = Device::new(Server, 0., 0., "l".into());
    switch.interfaces = ["C11", "C12", "C13", "C14"].map(|n| port(n, "")).into();
    assert!(!connector(&switch, &switch.interfaces[2]).is_power());
    assert_eq!(of(PatchPanel, "C13", ""), Network { fast: false });
}

#[test]
fn network_ports_are_told_apart_as_far_as_they_say() {
    let net = Network { fast: false };
    let table: &[(DeviceType, &str, &str, Connector)] = &[
        (Switch, "Gi1/0/1", "", net),
        (Switch, "Port 3", "", net),
        (Switch, "7", "", net),
        (Server, "Port 1", "", net),
        (Switch, "Te1/1", "", Network { fast: true }),
        (Switch, "xe-0/0/1", "", Network { fast: true }),
        (Switch, "Hu1/0/1", "", WideCage),
        (Switch, "x", "QSFP28", WideCage),
        (Switch, "x", "SFP+", Cage),
        // An SFP with an RJ45 in it goes in a cage all the same.
        (Switch, "x", "SFP RJ45", Cage),
        (Switch, "x", "1000BASE-T", Rj45),
        (Switch, "x", "LC/UPC", Fibre),
        (PatchPanel, "LC1", "", Fibre),
        (PatchPanel, "BNC1", "", Coax),
        (PatchPanel, "1", "", net),
        (Switch, "tty1", "", Console),
        (Router, "Con 0", "", Console),
        (Server, "x", "USB-C", Usb),
        (Olt, "PON1", "", Fibre),
        (Server, "x", "", Unknown),
        (Generic, "Blue one", "", Unknown),
        (Server, "", "", Unknown),
    ];
    for (kind, name, recorded, want) in table {
        assert_eq!(of(kind.clone(), name, recorded), *want, "{kind} {name} {recorded}");
    }
    let mut panel = Device::new(PatchPanel, 0., 0., "l".into());
    panel.look = Some("copper-48".into());
    assert_eq!(connector(&panel, &port("1", "")), Rj45);
}

#[test]
fn only_what_fits_can_be_joined() {
    let (c13, c14) = (power(OUT, Some(PowerSize::C13)), power(IN, Some(PowerSize::C13)));
    let (c19, c20) = (power(OUT, Some(PowerSize::C19)), power(IN, Some(PowerSize::C19)));
    let (outlet, inlet, some) = (power(OUT, None), power(IN, None), power(None, None));
    let wall = power(OUT, Some(PowerSize::Wall));
    let dc = power(IN, Some(PowerSize::Dc));
    let net = Network { fast: false };
    let good = [
        (c13, c14),
        (c19, c20),
        (outlet, inlet),
        (c13, inlet),
        (outlet, c20),
        (some, c14),
        (some, some),
        (wall, c14),
        (wall, c20),
        (Rj45, Rj45),
        (Rj45, Cage),
        (Cage, Cage),
        (Cage, Fibre),
        (WideCage, Fibre),
        (WideCage, Cage),
        (Fibre, Fibre),
        (net, Rj45),
        (net, Fibre),
        (net, WideCage),
        (net, Coax),
        (Coax, Coax),
        (Console, Rj45),
        (Console, Usb),
        (Console, net),
        (Usb, Usb),
    ];
    let bad = [
        (c13, c13),
        (c14, c14),
        (c13, c20),
        (c19, c14),
        (outlet, outlet),
        (inlet, c14),
        (c13, dc),
        (c13, Rj45),
        (c14, net),
        (some, Cage),
        (inlet, Fibre),
        (outlet, Coax),
        (c13, Console),
        (c14, Usb),
        (Rj45, Fibre),
        (Rj45, WideCage),
        (Coax, Rj45),
        (Coax, Fibre),
        (Console, Fibre),
        (Console, Cage),
        (Usb, WideCage),
    ];
    for (a, b) in good {
        assert!(fits(a, b) && fits(b, a), "{a:?} {b:?}");
    }
    for (a, b) in bad {
        assert!(!fits(a, b) && !fits(b, a), "{a:?} {b:?}");
    }
    for any in [c13, c14, c19, some, Rj45, Cage, WideCage, Fibre, Coax, Console, Usb, net, Unknown] {
        assert!(fits(any, Unknown) && fits(Unknown, any), "{any:?}");
    }
}

#[test]
fn a_refusal_says_what_would_work() {
    let device = |kind: DeviceType, name: &str| {
        let mut device = Device::new(kind, 0., 0., "l".into());
        device.name = name.into();
        device
    };
    let say = |a: (DeviceType, &str, &str), b: (DeviceType, &str, &str)| {
        let (x, y) = (device(a.0, "One"), device(b.0, "Two"));
        check((&x, &port(a.1, a.2)), (&y, &port(b.1, b.2))).unwrap_err().to_string()
    };
    let rj45 = (Switch, "Gi1/0/1", "RJ45");
    let inlet =
        "PSU-A is a power inlet. It takes a power cord, not a network cable. Join it to a power outlet.";
    assert_eq!(say((Server, "PSU-A", ""), rj45.clone()), inlet);
    assert_eq!(say(rj45.clone(), (Server, "PSU-A", "")), inlet);
    assert_eq!(
        say((Ups, "C13-1", ""), rj45.clone()),
        "C13-1 is a C13 outlet. It takes a power cord, not a network cable. Join it to a C14 inlet."
    );
    assert_eq!(
        say((Ups, "C13-1", ""), (Ups, "C13-2", "")),
        "C13-1 and C13-2 are both power outlets. Join one of them to a power inlet."
    );
    assert_eq!(
        say((Ups, "C19-1", ""), (Server, "PSU", "C14")),
        "C19-1 is a C19 outlet and PSU is a C14 inlet, so the plugs do not match. C19-1 takes a C20 inlet."
    );
    assert_eq!(
        say(rj45, (PatchPanel, "3", "LC")),
        "Gi1/0/1 is an RJ45 port and Two port 3 is a fibre port, and no cable fits both. \
         Join Gi1/0/1 to an RJ45 port, or one that takes an SFP module."
    );
}

#[test]
fn a_link_is_checked_by_the_ports_it_names() {
    let mut document = Document::new("Links");
    for (id, kind, name) in [("ups", Ups, "C13-1"), ("sw", Switch, "Gi1/0/1")] {
        let mut device = Device::new(kind, 0., 0., "l".into());
        (device.id, device.interfaces) = (id.into(), vec![port(name, ""), port("Mgmt", "")]);
        document.devices.insert(device);
    }
    let mut link = Link::new("ups".into(), "sw".into(), "l".into());
    assert_eq!(check_link(&document, &link), Ok(()));
    link.source_interface = Some("c13-1".into());
    link.target_interface = Some("Gi9".into());
    assert!(check_link(&document, &link).is_err());
    link.source_interface = Some("Mgmt".into());
    assert_eq!(check_link(&document, &link), Ok(()));
}

/// Names come from files, in any alphabet.
#[test]
fn strange_names_are_no_trouble() {
    for name in ["日本g", "é", "\0", "c", "c13c13", "GG", "g", "ß/1", "-", "１"] {
        for kind in ["", "gg", "10日g", "é"] {
            for device in [Switch, Ups, PatchPanel, Generic] {
                let _ = of(device, name, kind);
            }
        }
    }
}
