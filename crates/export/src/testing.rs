//! An invented design with something in every part of the format. Shared with the
//! `gallery` example.

use nexmap_model::*;

pub fn port(id: &str, name: &str) -> Interface {
    Interface { id: id.into(), ..Interface::new(name) }
}

fn ports(prefix: &str, count: usize, name: impl Fn(usize) -> String) -> Vec<Interface> {
    (1..=count).map(|i| port(&format!("{prefix}{i}"), &name(i))).collect()
}

pub fn device(document: &Document, id: &str, kind: DeviceType, x: f64, y: f64) -> Device {
    let layer = document.layers.at(0).map(|l| l.id.clone()).unwrap_or_default();
    Device { id: id.into(), name: id.into(), ..Device::new(kind, x, y, layer) }
}

pub fn link(document: &Document, id: &str, a: &str, b: &str) -> Link {
    let layer = document.layers.at(0).map(|l| l.id.clone()).unwrap_or_default();
    Link { id: id.into(), ..Link::new(a.into(), b.into(), layer) }
}

fn some(text: &str) -> Option<String> {
    Some(text.to_owned())
}

fn at(device: &str, port: &str) -> PortRef {
    PortRef { device_id: device.into(), iface_id: port.into() }
}

struct Spec {
    id: &'static str,
    kind: DeviceType,
    at: (f64, f64),
    make: (&'static str, &'static str),
    role: &'static str,
    ip: &'static str,
}

/// A two-floor office: two providers, paired firewalls and cores, three access
/// switches, servers, and two racks with patching and power.
pub fn office() -> Document {
    use DeviceType::*;
    let mut d = Document::new("Harbour Street");
    d.project.id = "harbour".into();
    d.project.created_at = "2026-03-02T09:00:00Z".into();
    d.project.updated_at = d.project.created_at.clone();
    d.project.description =
        "Head office network after the March refresh.\nThe two cores share every uplink.".into();
    let layer = d.layers.at(0).map(|l| l.id.clone()).unwrap_or_default();

    let place = |id: &str, name: &str, kind, parent: Option<&str>, code: Option<&str>| Location {
        id: id.into(),
        parent_id: parent.map(Into::into),
        code: code.map(Into::into),
        ..Location::new(name, kind)
    };
    d.locations.extend([
        place("hq", "Harbour Street", LocationKind::Site, None, Some("HQ")),
        place("f1", "First floor", LocationKind::Floor, Some("hq"), Some("1")),
        place("room", "Comms room", LocationKind::Room, Some("f1"), Some("CR1")),
        place("wh", "Quay warehouse", LocationKind::Site, None, Some("WH")),
    ]);

    for (id, name, colour) in [
        (10, "Staff", Some("#2563eb")),
        (20, "Voice", Some("#16a34a")),
        (30, "Guest Wi-Fi", Some("#f59e0b")),
        (40, "Servers", None),
        (99, "Management", None),
    ] {
        d.vlans.insert(Vlan {
            id: format!("v{id}").into(),
            color: colour.map(Into::into),
            ..Vlan::new(id, name)
        });
    }
    for (cidr, name, gateway, vlan) in [
        ("10.20.10.0/24", "Staff", "10.20.10.1", 10),
        ("10.20.20.0/24", "Voice", "10.20.20.1", 20),
        ("10.20.30.0/23", "Guest", "10.20.30.1", 30),
        ("10.20.40.0/26", "Servers", "10.20.40.1", 40),
        ("10.20.99.0/24", "Management", "10.20.99.1", 99),
    ] {
        d.subnets.insert(Subnet {
            id: format!("s{vlan}").into(),
            name: some(name),
            gateway: some(gateway),
            vlan_id: Some(vlan),
            ..Subnet::new(cidr)
        });
    }
    d.subnets.insert(Subnet {
        id: "s6".into(),
        name: some("Servers (IPv6)"),
        gateway: some("2001:db8:40::1"),
        vlan_id: Some(40),
        ..Subnet::new("2001:db8:40::/64")
    });

    let spec = |id, kind, at, make, role, ip| Spec { id, kind, at, make, role, ip };
    let gear = [
        spec("isp-a", Isp, (300., 0.), ("", ""), "", ""),
        spec("isp-b", Isp, (620., 0.), ("", ""), "", ""),
        spec("fw-01", Firewall, (300., 150.), ("Juniper", "SRX345"), "firewall", "10.20.99.2"),
        spec("fw-02", Firewall, (620., 150.), ("Juniper", "SRX345"), "firewall", "10.20.99.3"),
        spec("core-01", Switch, (300., 330.), ("Cisco", "Catalyst 9500-24Y4C"), "core", "10.20.99.11"),
        spec("core-02", Switch, (620., 330.), ("Cisco", "Catalyst 9500-24Y4C"), "core", "10.20.99.12"),
        spec("acc-01", Switch, (120., 540.), ("Cisco", "Catalyst 9300-48P"), "access", "10.20.99.21"),
        spec("acc-02", Switch, (460., 540.), ("Cisco", "Catalyst 9300-48P"), "access", "10.20.99.22"),
        spec("wh-sw", Switch, (800., 540.), ("MikroTik", "CRS326"), "access", "10.20.99.31"),
        spec("app-01", Server, (980., 250.), ("Dell", "PowerEdge R660"), "server", "10.20.40.10"),
        spec("app-02", Server, (980., 380.), ("Dell", "PowerEdge R660"), "server", "10.20.40.11"),
        spec("nas-01", Nas, (1130., 315.), ("Synology", "RS1221+"), "storage", "10.20.40.20"),
        spec("wlc-01", WirelessController, (20., 330.), ("Cisco", "9800-L"), "wireless", "10.20.99.41"),
        spec("ap-lobby", AccessPoint, (20., 710.), ("Cisco", "9120AX"), "wireless", "10.20.99.51"),
        spec("phone-12", IpPhone, (140., 710.), ("Yealink", "T54W"), "", "10.20.20.12"),
        spec("pc-reception", EndUser, (260., 710.), ("", ""), "", "10.20.10.50"),
        spec("printer-1", Printer, (400., 710.), ("Brother", "HL-L6400"), "", "10.20.10.60"),
        spec("ap-studio", AccessPoint, (530., 710.), ("Cisco", "9120AX"), "wireless", "10.20.99.52"),
        spec("cam-gate", Camera, (740., 710.), ("Axis", "P3265"), "", "10.20.99.61"),
        spec("scanner-3", Mobile, (880., 710.), ("Zebra", "TC58"), "", "10.20.30.14"),
    ];
    for s in gear {
        let text = |t: &str| (!t.is_empty()).then(|| t.to_owned());
        let place =
            if s.id.starts_with("wh") || matches!(s.id, "cam-gate" | "scanner-3") { "wh" } else { "hq" };
        let hosts = !matches!(s.kind, Isp);
        d.devices.insert(Device {
            vendor: text(s.make.0),
            model: text(s.make.1),
            role: text(s.role),
            management_ip: text(s.ip),
            location: hosts.then(|| if place == "wh" { "Quay warehouse" } else { "Harbour Street" }.into()),
            location_id: hosts.then(|| place.into()),
            ..device(&d, s.id, s.kind, s.at.0, s.at.1)
        });
    }
    let mut edit = |id: &str, change: &dyn Fn(&mut Device)| {
        d.devices.update(id, change);
    };
    for (id, name) in [("isp-a", "Northlight Fibre"), ("isp-b", "Coastline Telecom")] {
        edit(id, &|x| x.name = name.into());
    }
    edit("scanner-3", &|x| x.status = Some(Lifecycle::Planned));
    edit("printer-1", &|x| x.status = Some(Lifecycle::Maintenance));
    for fw in ["fw-01", "fw-02"] {
        edit(fw, &|x| x.interfaces = ports("p", 6, |i| format!("ge-0/0/{}", i - 1)));
    }
    edit("fw-01", &|x| x.interfaces[0].ip = some("192.0.2.2/30"));
    edit("fw-02", &|x| x.interfaces[0].ip = some("198.51.100.6/30"));
    for core in ["core-01", "core-02"] {
        edit(core, &|x| {
            x.interfaces = ports("p", 24, |i| format!("Twe1/0/{i}"));
            x.interfaces.iter_mut().for_each(|p| p.speed = some("25G"));
        });
    }
    for access in ["acc-01", "acc-02"] {
        edit(access, &|x| {
            x.interfaces = ports("p", 24, |i| format!("Gi1/0/{i}"));
            x.interfaces.extend(ports("u", 2, |i| format!("Te1/1/{i}")));
            x.interfaces.iter_mut().take(24).for_each(|p| p.vlan = Some(10));
            x.interfaces[1].vlan = Some(20);
        });
    }
    edit("wh-sw", &|x| x.interfaces = ports("p", 8, |i| format!("ether{i}")));
    for app in ["app-01", "app-02"] {
        edit(app, &|x| {
            x.interfaces = ports("p", 2, |i| format!("eno{i}"));
            x.interfaces.push(port("ilo", "idrac"));
        });
    }
    edit("nas-01", &|x| x.interfaces = ports("p", 2, |i| format!("eth{}", i - 1)));

    let mut n = 0;
    let mut join = |a: &str, ap: &str, b: &str, bp: &str, change: &dyn Fn(&mut Link)| {
        n += 1;
        let mut l = link(&d, &format!("l{n}"), a, b);
        l.source_iface_id = (!ap.is_empty()).then(|| ap.into());
        l.target_iface_id = (!bp.is_empty()).then(|| bp.into());
        l.arrow = Some(Arrow::None);
        change(&mut l);
        d.links.insert(l);
    };
    let trunk = |vlan: &'static str| {
        move |l: &mut Link| {
            l.mode = Some(LinkMode::Trunk);
            l.vlan = some(vlan);
            l.native_vlan = some("99");
            l.bandwidth = some("10G");
        }
    };
    join("isp-a", "", "fw-01", "p1", &|l| {
        l.bandwidth = some("1G");
        l.circuit_id = some("NL-20418");
        l.arrow = Some(Arrow::End);
    });
    join("isp-b", "", "fw-02", "p1", &|l| {
        l.bandwidth = some("500M");
        l.circuit_id = some("CT-7731");
        l.arrow = Some(Arrow::End);
    });
    join("fw-01", "p6", "fw-02", "p6", &|l| {
        l.name = some("HA sync");
        l.style = Some(LineStyle::Dashed);
    });
    join("fw-01", "p2", "core-01", "p1", &trunk("10,20,30,40,99"));
    join("fw-02", "p2", "core-02", "p1", &trunk("10,20,30,40,99"));
    for (p, name) in [("p23", "Peer link A"), ("p24", "Peer link B")] {
        join("core-01", p, "core-02", p, &|l| {
            l.name = some(name);
            l.bandwidth = some("25G");
            l.lacp = some("Po10");
        });
    }
    join("core-01", "p2", "acc-01", "u1", &trunk("10,20,30,99"));
    join("core-02", "p2", "acc-01", "u2", &trunk("10,20,30,99"));
    join("core-01", "p3", "acc-02", "u1", &trunk("10,20,30,99"));
    join("core-02", "p3", "acc-02", "u2", &trunk("10,20,30,99"));
    join("core-02", "p4", "wh-sw", "p1", &|l| {
        trunk("10,30,99")(l);
        l.name = some("Quay fibre");
        l.color = some("#7c3aed");
        l.width = Some(2.5);
    });
    join("core-01", "p5", "wlc-01", "", &trunk("30,99"));
    for (a, p, b) in [("core-02", "p6", "app-01"), ("core-02", "p7", "app-02")] {
        join(a, p, b, "p1", &|l| {
            l.vlan = some("40");
            l.mode = Some(LinkMode::Access);
            l.bandwidth = some("25G");
        });
    }
    join("app-01", "p2", "nas-01", "p1", &|l| l.routing = Some(Routing::Curved));
    join("app-02", "p2", "nas-01", "p2", &|l| l.routing = Some(Routing::Curved));
    for (a, p, b, vlan) in [
        ("acc-01", "p1", "ap-lobby", "30"),
        ("acc-01", "p2", "phone-12", "20"),
        ("acc-01", "p3", "pc-reception", "10"),
        ("acc-02", "p4", "printer-1", "10"),
        ("acc-02", "p5", "ap-studio", "30"),
        ("wh-sw", "p4", "cam-gate", "99"),
        ("wh-sw", "p5", "scanner-3", "30"),
    ] {
        join(a, p, b, "", &|l| {
            l.vlan = some(vlan);
            l.routing = Some(Routing::Orthogonal);
        });
    }

    let zone = |id: &str, label: &str, r: (f64, f64, f64, f64), fill: Option<&str>| {
        let bounds = Rect { x: r.0, y: r.1, width: r.2, height: r.3 };
        let mut o = CanvasObject::shape(bounds, ShapeKind::Rect, layer.clone());
        o.id = id.into();
        o.z = Some(-10.);
        if let ObjectContent::Shape { label: text, fill: own, .. } = &mut o.content {
            *text = some(label);
            *own = fill.map(Into::into);
        }
        o
    };
    d.objects.extend([
        zone("z1", "Comms room", (-30., 105., 770., 335.), None),
        zone("z2", "Server room", (930., 185., 300., 300.), Some("#f3f6fd")),
        zone("z3", "Office floor", (-30., 500., 690., 330.), None),
        zone("z4", "Quay warehouse", (700., 500., 290., 330.), None),
    ]);
    let mut note = CanvasObject::text(1040., 560., "", layer.clone());
    note.id = "n1".into();
    note.width = 210.;
    note.content = ObjectContent::Text {
        blocks: vec![
            Block::Heading {
                spans: vec![Span { text: "Before go-live".into(), marks: vec![] }],
                align: None,
            },
            Block::Bullets {
                items: [
                    "Label both ends of the quay fibre",
                    "Move the scanner to VLAN 30",
                    "Confirm the second circuit",
                ]
                .map(|t| vec![Span { text: t.into(), marks: vec![] }])
                .into(),
                align: None,
            },
        ],
        font_size: Some(13.),
        color: None,
        anchor: Some(Anchor::Device { id: "wh-sw".into() }),
        leader: None,
        rack_scope: None,
        role: None,
    };
    d.objects.insert(note);

    racks(&mut d);
    d.invariants = vec!["no-single-point-of-failure".into(), "every-subnet-has-gateway".into()];
    d.custom_rules.extend([
        CustomRule { id: "r1".into(), ..CustomRule::new(RuleKind::Connectivity, "access", "core", 2.) },
        CustomRule { id: "r2".into(), ..CustomRule::new(RuleKind::Count, "firewall", "", 2.) },
        CustomRule {
            id: "r3".into(),
            pattern: some("acc-##"),
            ..CustomRule::new(RuleKind::Naming, "access", "", 0.)
        },
    ]);
    d
}

fn racks(d: &mut Document) {
    let rack = |id: &str, name: &str, height, order| Rack {
        id: id.into(),
        location_id: Some("room".into()),
        max_watts: Some(5000.),
        max_weight_kg: Some(800.),
        order: Some(order),
        ..Rack::new(name, height)
    };
    d.racks.extend([rack("ra", "CR1-A", 24, 0.), rack("rb", "CR1-B", 24, 1.)]);
    let mount = |d: &mut Document, id: &str, rack: &str, ru, span, watts, kg, price: Option<f64>| {
        d.devices.update(id, |x| {
            x.rack_id = Some(rack.into());
            x.ru = Some(ru);
            x.ru_span = Some(span);
            x.watts = Some(watts);
            x.weight_kg = Some(kg);
            x.price_usd = price;
            x.power_feed = Some(PowerFeed::Both);
        });
    };
    mount(d, "fw-01", "ra", 20, 1, 110., 5., Some(3200.));
    mount(d, "core-01", "ra", 17, 1, 420., 12., Some(14500.));
    mount(d, "acc-01", "ra", 14, 1, 350., 8., Some(6100.));
    mount(d, "acc-02", "ra", 12, 1, 350., 8., Some(6100.));
    mount(d, "fw-02", "rb", 20, 1, 110., 5., Some(3200.));
    mount(d, "core-02", "rb", 17, 1, 420., 12., Some(14500.));
    mount(d, "app-01", "rb", 10, 1, 480., 18., Some(9400.));
    mount(d, "app-02", "rb", 8, 1, 480., 18., Some(9400.));
    mount(d, "nas-01", "rb", 5, 2, 160., 14., None);

    let parked = |d: &Document, id: &str, kind, rack: &str, ru, span| Device {
        rack_id: Some(rack.into()),
        ru: Some(ru),
        ru_span: Some(span),
        ..device(d, id, kind, -9999., -9999.)
    };
    for (id, rack) in [("pp-a", "ra"), ("pp-b", "rb")] {
        let mut panel = Device {
            vendor: some("Panduit"),
            model: some("24-port Cat6A"),
            ..parked(d, id, DeviceType::PatchPanel, rack, 22, 1)
        };
        for i in 1..=24 {
            let (front, rear) = (format!("f{i}"), format!("r{i}"));
            panel.interfaces.push(Interface {
                through_to: Some(rear.as_str().into()),
                ..port(&front, &format!("{i:02}"))
            });
            panel.interfaces.push(Interface {
                side: Some(Face::Rear),
                through_to: Some(front.as_str().into()),
                ..port(&rear, &format!("{i:02}"))
            });
        }
        d.devices.insert(panel);
    }
    for (id, rack, ru) in [("cm-01", "ra", 21), ("cm-02", "ra", 13), ("cm-03", "rb", 21)] {
        let manager = Device {
            rack_accessory: Some(RackAccessory::CableManager),
            ..parked(d, id, DeviceType::Generic, rack, ru, 1)
        };
        d.devices.insert(manager);
    }
    for rack in ["ra", "rb"] {
        for (feed, bay) in [(PowerFeed::A, Bay::Left), (PowerFeed::B, Bay::Right)] {
            let id = format!("pdu-{}-{}", &rack[1..], feed.as_str().to_lowercase());
            let strip = Device {
                mount: Some(Mount::Rail),
                side: Some(Face::Rear),
                bay: Some(bay),
                power_feed: Some(feed),
                rated_amps: Some(16.),
                rated_volts: Some(230.),
                interfaces: ports("o", 12, |i| format!("C13-{i}")),
                ..parked(d, &id, DeviceType::Ups, rack, 1, 24)
            };
            d.devices.insert(strip);
        }
    }
    let ups = Device {
        vendor: some("APC"),
        model: some("SMT3000RMI2U"),
        rated_watts: Some(2700.),
        weight_kg: Some(44.),
        power_feed: Some(PowerFeed::A),
        ..parked(d, "ups-01", DeviceType::Ups, "ra", 1, 2)
    };
    d.devices.insert(ups);

    let mut n = 0;
    let mut cable = |a: (&str, &str), b: (&str, &str), colour: &str, label: &str, feet: Option<f64>| {
        n += 1;
        let mut c = RackCable::new(at(a.0, a.1), at(b.0, b.1), colour);
        c.id = format!("c{n}").into();
        c.label = (!label.is_empty()).then(|| label.to_owned());
        c.length_ft = feet;
        d.rack_cables.insert(c);
    };
    cable(("fw-01", "p2"), ("core-01", "p1"), "#2563eb", "FW1-CORE1", Some(3.));
    cable(("fw-02", "p2"), ("core-02", "p1"), "#2563eb", "FW2-CORE2", Some(3.));
    cable(("core-01", "p23"), ("core-02", "p23"), "#7c3aed", "PEER-A", Some(15.));
    cable(("core-01", "p24"), ("core-02", "p24"), "#7c3aed", "PEER-B", Some(15.));
    cable(("core-01", "p2"), ("acc-01", "u1"), "#06b6d4", "UP-1A", Some(3.));
    cable(("core-02", "p2"), ("acc-01", "u2"), "#06b6d4", "UP-1B", Some(15.));
    cable(("core-01", "p3"), ("acc-02", "u1"), "#06b6d4", "UP-2A", Some(5.));
    cable(("core-02", "p3"), ("acc-02", "u2"), "#06b6d4", "UP-2B", Some(15.));
    cable(("core-02", "p6"), ("app-01", "p1"), "#f59e0b", "", Some(5.));
    cable(("core-02", "p7"), ("app-02", "p1"), "#f59e0b", "", None);
    for i in 1..=8 {
        cable(("acc-01", &format!("p{i}")), ("pp-a", &format!("f{i}")), "#6b7280", "", Some(5.));
    }
}
