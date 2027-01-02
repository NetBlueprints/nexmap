//! Probes the Sheet, Health and the order after a power cut around patch panels,
//! wall outlets, planned gear and duplicate names.
#![allow(clippy::unwrap_used)]

use nexmap_export::{
    document::{Section, outline},
    onesheet::{Facts, Shape, Sheet, SheetOptions, Tolls},
};
use nexmap_model::*;
use nexmap_running::plan::Alones;

fn sheet_text(d: &Document) -> String {
    let f = Facts::read(d);
    let t = Tolls::new(&f);
    let sheet = Sheet::new(&f, &SheetOptions::default(), &t);
    sheet
        .pages
        .iter()
        .flat_map(|p| p.marks.iter())
        .filter_map(|m| if let Shape::Text { text, .. } = &m.shape { Some(text.as_str()) } else { None })
        .collect::<Vec<_>>()
        .join(" ")
}

fn section<'a>(all: &'a [Section], title: &str) -> Option<&'a Section> {
    all.iter().find_map(|s| if s.title == title { Some(s) } else { section(&s.sections, title) })
}

fn health_report(d: &Document) -> nexmap_engine::health::HealthReport {
    let mut report = nexmap_engine::analyze_health(d);
    report.granted.extend(nexmap_running::net::planned_in_health(d));
    let points = nexmap_engine::health::single_points(d);
    Alones::of(d, &points, &|| false).unwrap().add_to(d, &mut report);
    report
}

fn outlets() -> Document {
    nexmap_model::load(include_bytes!("../../rack/tests/outlets.nexmap")).unwrap().document
}

#[test]
fn console_cable_on_rj45_port_is_not_free_on_sheet() {
    let mut d = Document::new("Site");
    let layer = d.layers.at(0).unwrap().id.clone();
    let sw_p1 = Interface { kind: Some("RJ45".into()), ..Interface::new("Gi1/0/1") };
    let sw_p2 = Interface { kind: Some("RJ45".into()), ..Interface::new("Gi1/0/2") };
    let srv_con = Interface { kind: Some("Console".into()), ..Interface::new("Console") };
    let fw_p1 = Interface { kind: Some("RJ45".into()), ..Interface::new("LAN") };
    let sw = Device {
        id: "sw".into(),
        name: "SW-1".into(),
        interfaces: vec![sw_p1.clone(), sw_p2.clone()],
        ..Device::new(DeviceType::Switch, 0., 0., layer.clone())
    };
    let srv = Device {
        id: "srv".into(),
        name: "SRV-1".into(),
        interfaces: vec![srv_con.clone()],
        ..Device::new(DeviceType::Server, 100., 0., layer.clone())
    };
    let fw = Device {
        id: "fw".into(),
        name: "FW-1".into(),
        interfaces: vec![fw_p1.clone()],
        ..Device::new(DeviceType::Firewall, -100., 0., layer.clone())
    };
    d.devices.extend([fw, sw, srv]);
    let srv2_p1 = Interface { kind: Some("RJ45".into()), ..Interface::new("eth0") };
    let srv2 = Device {
        id: "srv2".into(),
        name: "SRV-2".into(),
        interfaces: vec![srv2_p1.clone()],
        ..Device::new(DeviceType::Server, 100., 100., layer.clone())
    };
    let sw_p3 = Interface { kind: Some("RJ45".into()), ..Interface::new("Gi1/0/3") };
    d.devices.update("sw", |s| s.interfaces.push(sw_p3.clone()));
    d.devices.insert(srv2);
    // Uplink fw -> sw Gi1/0/1, console cable sw Gi1/0/2 -> srv Console, ethernet sw Gi1/0/3 -> srv2.
    d.rack_cables.insert(RackCable::new(
        PortRef { device_id: "fw".into(), iface_id: fw_p1.id },
        PortRef { device_id: "sw".into(), iface_id: sw_p1.id },
        "#000",
    ));
    d.rack_cables.insert(RackCable::new(
        PortRef { device_id: "sw".into(), iface_id: sw_p3.id },
        PortRef { device_id: "srv2".into(), iface_id: srv2_p1.id },
        "#2563eb",
    ));
    d.rack_cables.insert(RackCable {
        kind: Some(CableKind::Console),
        ..RackCable::new(
            PortRef { device_id: "sw".into(), iface_id: sw_p2.id },
            PortRef { device_id: "srv".into(), iface_id: srv_con.id },
            "#38bdf8",
        )
    });
    let words = sheet_text(&d);
    println!("console_cable sheet: {words}");
    assert!(!words.split_whitespace().any(|w| w == "free"), "Called cabled port free: {words}");
    let phone = String::from_utf8(
        nexmap_export::viewer::html(&d, &nexmap_export::diagram::DiagramOptions::default()).bytes,
    )
    .unwrap();
    assert!(
        !phone.contains(">Gi1/0/2</span><span class=\"quiet\">free<"),
        "Phone sheet called cabled port free!"
    );
}

#[test]
fn cable_through_two_panels_without_far_end_is_not_free() {
    let mut d = Document::new("Site");
    let layer = d.layers.at(0).unwrap().id.clone();
    let sw_p1 = Interface::new("1");
    let sw_p2 = Interface::new("2");
    let fw_p1 = Interface::new("LAN");
    let pp1_f = Interface { side: Some(Face::Front), ..Interface::new("1") };
    let pp1_r =
        Interface { side: Some(Face::Rear), through_to: Some(pp1_f.id.clone()), ..Interface::new("1-rear") };
    let mut pp1_f = pp1_f;
    pp1_f.through_to = Some(pp1_r.id.clone());
    let pp2_f = Interface { side: Some(Face::Front), ..Interface::new("1") };

    d.devices.insert(Device {
        id: "fw".into(),
        name: "FW-1".into(),
        interfaces: vec![fw_p1.clone()],
        ..Device::new(DeviceType::Firewall, -100., 0., layer.clone())
    });
    let sw_p3 = Interface::new("3");
    let srv_p1 = Interface::new("eth0");
    d.devices.insert(Device {
        id: "sw".into(),
        name: "SW-1".into(),
        interfaces: vec![sw_p1.clone(), sw_p2.clone(), sw_p3.clone()],
        ..Device::new(DeviceType::Switch, 0., 0., layer.clone())
    });
    d.devices.insert(Device {
        id: "srv".into(),
        name: "SRV-1".into(),
        interfaces: vec![srv_p1.clone()],
        ..Device::new(DeviceType::Server, 0., 100., layer.clone())
    });
    d.devices.insert(Device {
        id: "pp1".into(),
        name: "PP-1".into(),
        interfaces: vec![pp1_f.clone(), pp1_r.clone()],
        ..Device::new(DeviceType::PatchPanel, 50., 0., layer.clone())
    });
    d.devices.insert(Device {
        id: "pp2".into(),
        name: "PP-2".into(),
        interfaces: vec![pp2_f.clone()],
        ..Device::new(DeviceType::PatchPanel, 100., 0., layer.clone())
    });
    d.rack_cables.insert(RackCable::new(
        PortRef { device_id: "fw".into(), iface_id: fw_p1.id },
        PortRef { device_id: "sw".into(), iface_id: sw_p1.id },
        "#000",
    ));
    d.rack_cables.insert(RackCable::new(
        PortRef { device_id: "sw".into(), iface_id: sw_p3.id },
        PortRef { device_id: "srv".into(), iface_id: srv_p1.id },
        "#2563eb",
    ));
    d.rack_cables.insert(RackCable::new(
        PortRef { device_id: "sw".into(), iface_id: sw_p2.id },
        PortRef { device_id: "pp1".into(), iface_id: pp1_f.id },
        "#000",
    ));
    d.rack_cables.insert(RackCable::new(
        PortRef { device_id: "pp1".into(), iface_id: pp1_r.id },
        PortRef { device_id: "pp2".into(), iface_id: pp2_f.id },
        "#000",
    ));
    let words = sheet_text(&d);
    println!("two panels sheet: {words}");
    assert!(!words.split_whitespace().any(|w| w == "free"), "{words}");
}

#[test]
fn planned_wall_outlet_is_not_counted_as_active_gear_in_health_note() {
    let mut d = outlets();
    // Mark empty wall outlet W-103 Planned.
    d.devices.update("o3", |o| o.status = Some(Lifecycle::Planned));
    let said = nexmap_running::net::planned_in_health(&d);
    println!("planned_in_health with planned wall outlet: {said:?}");
    let all = outline(&d, "2027-01-01").sections;
    let h = section(&all, "Health and risks").unwrap();
    println!("Health bullets: {:?}", h.bullets);
    // W-103 is a passive wall socket, not counted in Lifelines.
    assert!(said.is_none(), "Passive planned wall outlet counted by planned_in_health: {said:?}");
}

#[test]
fn duplicate_device_names_and_port_counts() {
    let mut d = Document::new("Site");
    let layer = d.layers.at(0).unwrap().id.clone();
    let sw1_p1 = Interface::new("1");
    let sw1_p2 = Interface::new("2");
    let sw2_p1 = Interface::new("1");
    let pc1_p = Interface::new("eth0");
    let pc2_p = Interface::new("eth0");
    d.devices.insert(Device {
        id: "sw1".into(),
        name: "SW-1".into(),
        interfaces: vec![sw1_p1.clone(), sw1_p2.clone()],
        ..Device::new(DeviceType::Switch, 0., 0., layer.clone())
    });
    d.devices.insert(Device {
        id: "sw2".into(),
        name: "SW-1".into(),
        interfaces: vec![sw2_p1.clone()],
        ..Device::new(DeviceType::Switch, 200., 0., layer.clone())
    });
    d.devices.insert(Device {
        id: "pc1".into(),
        name: "PC-1".into(),
        interfaces: vec![pc1_p.clone()],
        ..Device::new(DeviceType::EndUser, 0., 100., layer.clone())
    });
    d.devices.insert(Device {
        id: "pc2".into(),
        name: "PC-2".into(),
        interfaces: vec![pc2_p.clone()],
        ..Device::new(DeviceType::EndUser, 200., 100., layer.clone())
    });
    d.links.insert(Link::new("sw1".into(), "sw2".into(), layer.clone()));
    d.links.insert(Link::new("sw1".into(), "pc1".into(), layer.clone()));
    d.links.insert(Link::new("sw2".into(), "pc2".into(), layer.clone()));
    d.services.insert(Service {
        id: "s1".into(),
        runs_on: vec![Target::device("pc1".into())],
        ..Service::new("Files")
    });
    d.services.insert(Service {
        id: "s2".into(),
        runs_on: vec![Target::device("pc2".into())],
        ..Service::new("Files")
    });

    let all = outline(&d, "2027-01-01").sections;
    let h = section(&all, "Health and risks").unwrap();
    let sum = section(&all, "Summary").unwrap();
    let f = Facts::read(&d);
    let t = Tolls::new(&f);
    let report = health_report(&d);
    let power_cut = section(&all, "After a power cut");
    println!("Health points: {:?}, score: {}", report.single_points, report.score);
    println!("Health section: {:?} {:?}", h.figures, h.table);
    println!("Summary: {:?}", sum.paragraphs);
    println!("Tolls all: {:?}", t.all);
    println!("After a power cut: {:?}", power_cut.map(|s| (&s.intro, &s.table)));
    assert_eq!(report.single_points.len(), t.all.len(), "Health vs Tolls mismatch");
}

#[test]
fn open_panel_port_counts_on_sheet_and_phone_page() {
    let mut d = outlets();
    d.links.remove("k2");
    d.remove_devices(&["cam", "pc", "o1", "o2", "o3"].into_iter().map(Id::from).collect());
    // Add uplink to fw so SW-1 is a band in Sheet & phone.
    let f1 = d.devices.get("fw").unwrap().interfaces[0].id.clone();
    let s8 = d.devices.get("sw").unwrap().interfaces[7].id.clone();
    d.rack_cables.insert(RackCable::new(
        PortRef { device_id: "fw".into(), iface_id: f1 },
        PortRef { device_id: "sw".into(), iface_id: s8 },
        "#000",
    ));
    // With a second machine on it the switch has a list of its ports of its own.
    let layer = d.layers.at(0).unwrap().id.clone();
    let port = Interface { id: "nas-0".into(), ..Interface::new("LAN") };
    d.devices.insert(Device {
        id: "nas".into(),
        name: "NAS-1".into(),
        interfaces: vec![port],
        ..Device::new(DeviceType::Nas, 300., 300., layer)
    });
    let s7 = d.devices.get("sw").unwrap().interfaces[6].id.clone();
    d.rack_cables.insert(RackCable::new(
        PortRef { device_id: "nas".into(), iface_id: "nas-0".into() },
        PortRef { device_id: "sw".into(), iface_id: s7 },
        "#000",
    ));
    let html = String::from_utf8(
        nexmap_export::viewer::html(&d, &nexmap_export::diagram::DiagramOptions::default()).bytes,
    )
    .unwrap();
    let all = outline(&d, "2027-01-01").sections;
    let map = section(&all, "Port map").unwrap();
    let switch = map.sections.iter().find(|s| s.title == "SW-1").unwrap();
    assert_eq!(switch.intro, "5 of 8 ports connected.");
    let counts: Vec<_> = html.match_indices(" in use</span>").map(|(i, _)| &html[i - 1..i]).collect();
    assert!(counts.contains(&"5"), "{counts:?}");
}

#[test]
fn two_patch_panels_with_same_name_health_count() {
    let mut d = Document::new("Site");
    let layer = d.layers.at(0).unwrap().id.clone();
    let sw_p1 = Interface::new("1");
    let sw_p2 = Interface::new("2");
    let pp1_p1 = Interface::new("1");
    let pp2_p1 = Interface::new("1");
    d.devices.insert(Device {
        id: "sw".into(),
        name: "SW-1".into(),
        interfaces: vec![sw_p1.clone(), sw_p2.clone()],
        ..Device::new(DeviceType::Switch, 0., 0., layer.clone())
    });
    d.devices.insert(Device {
        id: "pp1".into(),
        name: "PP-1".into(),
        interfaces: vec![pp1_p1.clone()],
        ..Device::new(DeviceType::PatchPanel, 100., 0., layer.clone())
    });
    d.devices.insert(Device {
        id: "pp2".into(),
        name: "PP-1".into(),
        interfaces: vec![pp2_p1.clone()],
        ..Device::new(DeviceType::PatchPanel, 200., 0., layer.clone())
    });
    d.rack_cables.insert(RackCable::new(
        PortRef { device_id: "sw".into(), iface_id: sw_p1.id },
        PortRef { device_id: "pp1".into(), iface_id: pp1_p1.id },
        "#000",
    ));
    d.rack_cables.insert(RackCable::new(
        PortRef { device_id: "sw".into(), iface_id: sw_p2.id },
        PortRef { device_id: "pp2".into(), iface_id: pp2_p1.id },
        "#000",
    ));
    let report = health_report(&d);
    let all = outline(&d, "2027-01-01").sections;
    let h = section(&all, "Health and risks").unwrap();
    let words = sheet_text(&d);
    println!("two panels same name health open: {:?}", report.open);
    println!("two panels same name doc health bullets: {:?}", h.bullets);
    println!("two panels same name sheet: {words}");
}

#[test]
fn planned_switch_and_active_server_with_open_ends_agree_everywhere() {
    let mut d = outlets();
    d.links.remove("k2");
    d.remove_devices(&["cam", "pc", "o1", "o2", "o3"].into_iter().map(Id::from).collect());
    // Active server on planned switch, plus 3 open panel ports.
    let srv_p = Interface::new("eth0");
    let sw_p4 = Interface::new("4");
    d.devices.update("sw", |s| {
        s.status = Some(Lifecycle::Planned);
        s.interfaces.push(sw_p4.clone());
    });
    d.devices.insert(Device {
        id: "srv".into(),
        name: "SRV-1".into(),
        interfaces: vec![srv_p.clone()],
        ..Device::new(DeviceType::Server, 100., 100., d.layers.at(0).unwrap().id.clone())
    });
    d.links.insert(Link::new("sw".into(), "srv".into(), d.layers.at(0).unwrap().id.clone()));
    d.services.insert(Service::new("Files"));

    let report = health_report(&d);
    let all = outline(&d, "2027-01-01").sections;
    let h = section(&all, "Health and risks").unwrap();
    let sum = section(&all, "Summary").unwrap();
    let pc = section(&all, "After a power cut");
    println!(
        "planned sw + active srv health: score={} open={:?} granted={:?}",
        report.score, report.open, report.granted
    );
    println!("doc health: {:?} {:?}", h.figures, h.bullets);
    println!("doc summary: {:?}", sum.paragraphs);
    println!("after power cut: {:?}", pc.map(|s| (&s.intro, &s.table)));
}

#[test]
fn all_planned_network_with_open_ends_and_two_services_named_files() {
    let mut d = outlets();
    d.links.remove("k2");
    d.remove_devices(&["cam", "pc", "o1", "o2", "o3"].into_iter().map(Id::from).collect());
    for id in d.devices.ids().cloned().collect::<Vec<_>>() {
        d.devices.update(id.as_str(), |dev| dev.status = Some(Lifecycle::Planned));
    }
    d.services.insert(Service {
        id: "f1".into(),
        runs_on: vec![Target::device("fw".into())],
        ..Service::new("Files")
    });
    d.services.insert(Service { id: "f2".into(), ..Service::new("Files") });

    let report = health_report(&d);
    let all = outline(&d, "2027-01-01").sections;
    let h = section(&all, "Health and risks").unwrap();
    let sum = section(&all, "Summary").unwrap();
    let pc = section(&all, "After a power cut");
    println!(
        "all planned health: score={} not_known={} open={:?}",
        report.score, report.not_known, report.open
    );
    println!("all planned doc health: {:?} {:?}", h.figures, h.bullets);
    println!("all planned doc summary: {:?}", sum.paragraphs);
    println!("all planned power cut: {:?}", pc.map(|s| (&s.intro, &s.table)));
}

#[test]
fn two_ups_with_one_name_one_planned_one_active() {
    let mut d = Document::new("Site");
    let layer = d.layers.at(0).unwrap().id.clone();
    d.devices.insert(Device {
        id: "u1".into(),
        name: "UPS-1".into(),
        status: None,
        ..Device::new(DeviceType::Ups, 0., 0., layer.clone())
    });
    d.devices.insert(Device {
        id: "u2".into(),
        name: "UPS-1".into(),
        status: Some(Lifecycle::Planned),
        ..Device::new(DeviceType::Ups, 100., 0., layer.clone())
    });
    d.devices.insert(Device {
        id: "s1".into(),
        name: "SRV-1".into(),
        ..Device::new(DeviceType::Server, 0., 100., layer.clone())
    });
    d.devices.insert(Device {
        id: "s2".into(),
        name: "SRV-2".into(),
        ..Device::new(DeviceType::Server, 100., 100., layer.clone())
    });
    d.plugs.insert(Plug::new("s1".into(), Some("u1".into())));
    d.plugs.insert(Plug::new("s2".into(), Some("u2".into())));
    let report = health_report(&d);
    let all = outline(&d, "2027-01-01").sections;
    let h = section(&all, "Health and risks").unwrap();
    println!("two UPS same name health: points={:?} granted={:?}", report.single_points, report.granted);
    println!("two UPS same name doc health: {:?} {:?}", h.bullets, h.table);
}
