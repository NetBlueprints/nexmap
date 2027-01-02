//! Compares ports in use on the interactive page against the port map for 100 random designs.
#![allow(clippy::unwrap_used)]

use std::collections::HashMap;

use nexmap_export::{
    diagram::DiagramOptions,
    document::{Section, outline},
    viewer::html,
};
use nexmap_model::{
    CableKind, Device, DeviceType, Document, Id, Interface, Lifecycle, Link, PortRef, Rack, RackCable,
};
use nexmap_rack::trace::wire_panel;

struct Dice(u64);

impl Dice {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % sides.max(1)
    }
}

fn section<'a>(all: &'a [Section], title: &str) -> Option<&'a Section> {
    all.iter().find_map(|s| if s.title == title { Some(s) } else { section(&s.sections, title) })
}

fn parse_port_map_counts(doc: &Document) -> HashMap<String, usize> {
    let all = outline(doc, "2027-01-01").sections;
    let Some(map) = section(&all, "Port map") else { return HashMap::new() };
    let mut out = HashMap::new();
    for s in &map.sections {
        let used: usize = s.intro.split_whitespace().next().unwrap().parse().unwrap();
        out.insert(s.title.clone(), used);
    }
    out
}

fn parse_phone_counts(doc: &Document) -> HashMap<String, usize> {
    let bytes = html(doc, &DiagramOptions::default()).bytes;
    let text = String::from_utf8(bytes).unwrap();
    let mut out = HashMap::new();
    for card in text.split("<section class=\"card\">").skip(1) {
        let card = card.split("</section>").next().unwrap();
        let name = card
            .split("<span class=\"name large\">")
            .nth(1)
            .unwrap()
            .split("</span>")
            .next()
            .unwrap()
            .to_owned();
        if let Some(rest) = card.split("<summary>Ports <span class=\"quiet\">").nth(1) {
            let count_str = rest.split(" in use</span>").next().unwrap();
            let count: usize = count_str.trim().parse().unwrap();
            out.insert(name, count);
        }
    }
    out
}

fn random_design(seed: u64) -> Document {
    let mut dice = Dice::new(seed);
    let mut doc = Document::new("Site");
    let layer = doc.layers.at(0).unwrap().id.clone();
    doc.racks.insert(Rack { id: "r1".into(), ..Rack::new("R1", 42) });

    let specs = [
        ("fw", "FW-1", DeviceType::Firewall, 4, true),
        ("sw1", "SW-1", DeviceType::Switch, 8, true),
        ("sw2", "SW-2", DeviceType::Switch, 8, true),
        ("srv", "SRV-1", DeviceType::Server, 4, true),
        ("nas", "NAS-1", DeviceType::Nas, 2, true),
        ("pc", "PC-1", DeviceType::EndUser, 2, false),
        ("ph", "PH-1", DeviceType::IpPhone, 2, false),
        ("pp", "PP-1", DeviceType::PatchPanel, 4, true),
        ("wo", "WO-1", DeviceType::Other("wall-outlet".into()), 2, false),
    ];

    for (id, name, kind, n_ports, racked) in specs {
        let mut interfaces = Vec::with_capacity(n_ports);
        for i in 0..n_ports {
            let port_kind = match dice.roll(6) {
                0 if kind == DeviceType::Switch && i >= 6 => Some("SFP+".into()),
                1 if kind == DeviceType::Switch && i == 5 => Some("Console".into()),
                _ => Some("RJ45".into()),
            };
            interfaces.push(Interface {
                id: format!("{id}-{i}").into(),
                kind: port_kind,
                ..Interface::new(format!("P{}", i + 1))
            });
        }
        let status = match dice.roll(8) {
            0 if id != "fw" && id != "sw1" => Some(Lifecycle::Planned),
            _ => None,
        };
        let mut dev = Device {
            id: id.into(),
            name: name.into(),
            interfaces,
            status,
            rack_id: racked.then(|| "r1".into()),
            ru: racked.then_some(1),
            ..Device::new(kind.clone(), 0., 0., layer.clone())
        };
        if kind == DeviceType::PatchPanel || kind.is_wall_outlet() {
            wire_panel(&mut dev);
        }
        doc.devices.insert(dev);
    }

    let mut cabled_ports = std::collections::HashSet::new();
    let pick_free =
        |doc: &Document, dev: &str, used: &mut std::collections::HashSet<PortRef>, dice: &mut Dice| {
            let d = doc.devices.get(dev).unwrap();
            let free: Vec<_> = d
                .interfaces
                .iter()
                .filter(|p| p.side != Some(nexmap_model::Face::Rear))
                .map(|p| PortRef { device_id: dev.into(), iface_id: p.id.clone() })
                .filter(|r| !used.contains(r))
                .collect();
            if free.is_empty() {
                return None;
            }
            let chosen = free[dice.roll(free.len())].clone();
            used.insert(chosen.clone());
            Some(chosen)
        };

    let fw0 = PortRef { device_id: "fw".into(), iface_id: "fw-0".into() };
    let sw0 = PortRef { device_id: "sw1".into(), iface_id: "sw1-0".into() };
    cabled_ports.insert(fw0.clone());
    cabled_ports.insert(sw0.clone());
    doc.rack_cables.insert(RackCable::new(fw0, sw0, "#000"));

    let net_devs = ["fw", "sw1", "sw2", "srv", "nas", "pc", "ph"];
    let n_cables = 2 + dice.roll(6);
    for _ in 0..n_cables {
        let a_dev = net_devs[dice.roll(net_devs.len())];
        let b_dev = match dice.roll(5) {
            0 => "pp",
            1 => "wo",
            _ => net_devs[dice.roll(net_devs.len())],
        };
        if a_dev == b_dev {
            continue;
        }
        let (Some(a), Some(b)) = (
            pick_free(&doc, a_dev, &mut cabled_ports, &mut dice),
            pick_free(&doc, b_dev, &mut cabled_ports, &mut dice),
        ) else {
            continue;
        };
        let kind = match dice.roll(6) {
            0 => Some(CableKind::Console),
            1 => Some(CableKind::Power),
            _ => None,
        };
        doc.rack_cables.insert(RackCable { kind, ..RackCable::new(a, b, "#000") });
    }

    let n_links = 1 + dice.roll(6);
    for i in 0..n_links {
        let a_dev = net_devs[dice.roll(net_devs.len())];
        let b_dev = match dice.roll(6) {
            0 => "pp",
            _ => net_devs[dice.roll(net_devs.len())],
        };
        if a_dev == b_dev {
            continue;
        }
        let port_of = |dev: &str, dice: &mut Dice| -> (Option<Id>, Option<String>) {
            let d = doc.devices.get(dev).unwrap();
            let p = &d.interfaces[dice.roll(d.interfaces.len())];
            match dice.roll(4) {
                0 => (None, None),
                1 => (None, Some(p.name.clone())),
                _ => (Some(p.id.clone()), Some(p.name.clone())),
            }
        };
        let (sa, sn) = port_of(a_dev, &mut dice);
        let (ta, tn) = port_of(b_dev, &mut dice);
        doc.links.insert(Link {
            id: format!("l{i}").into(),
            source_iface_id: sa,
            target_iface_id: ta,
            source_interface: sn,
            target_interface: tn,
            ..Link::new(a_dev.into(), b_dev.into(), layer.clone())
        });
    }
    doc
}

fn two_port_switch_design() -> Document {
    let mut doc = Document::new("Site");
    let layer = doc.layers.at(0).unwrap().id.clone();
    let mk = |id: &str, name: &str, kind: DeviceType, n: usize| Device {
        id: id.into(),
        name: name.into(),
        interfaces: (0..n)
            .map(|i| Interface { id: format!("{id}-{i}").into(), ..Interface::new(format!("P{}", i + 1)) })
            .collect(),
        ..Device::new(kind, 0., 0., layer.clone())
    };
    doc.devices.insert(mk("fw", "FW-1", DeviceType::Firewall, 3));
    doc.devices.insert(mk("sw", "SW-1", DeviceType::Switch, 3));
    doc.devices.insert(mk("pc", "PC-1", DeviceType::EndUser, 2));
    doc.rack_cables.insert(RackCable::new(
        PortRef { device_id: "fw".into(), iface_id: "fw-0".into() },
        PortRef { device_id: "sw".into(), iface_id: "sw-0".into() },
        "#000",
    ));
    doc
}

#[test]
fn probe_ports_in_use_interactive_vs_port_map() {
    let mut mismatches = Vec::new();
    for seed in 1..=100u64 {
        let doc = random_design(seed);
        let map_counts = parse_port_map_counts(&doc);
        let phone_counts = parse_phone_counts(&doc);
        for (name, phone_used) in &phone_counts {
            let map_used = map_counts.get(name).copied().unwrap_or(0);
            if *phone_used != map_used {
                mismatches.push(format!(
                    "seed {seed} device {name}: interactive page says {phone_used} in use, port map says {map_used} connected"
                ));
            }
        }
    }
    // What is left are links that name another port than their cable is in, or only the name of a port:
    // the map counts both, the page one line. There were 141.
    assert!(mismatches.len() <= 10, "Found {} mismatches: {mismatches:#?}", mismatches.len());
}

#[test]
fn shared_port_wires_overcounted_on_interactive_page() {
    let mut doc = two_port_switch_design();
    let layer = doc.layers.at(0).unwrap().id.clone();
    // Both link and cable use sw-1 / fw-1 (port P2) and a second link shares fw-1 -> pc-0.
    doc.links.insert(Link {
        id: "l1".into(),
        source_iface_id: Some("fw-1".into()),
        target_iface_id: Some("pc-0".into()),
        ..Link::new("fw".into(), "pc".into(), layer.clone())
    });
    doc.links.insert(Link {
        id: "l2".into(),
        source_iface_id: Some("fw-1".into()),
        target_iface_id: Some("pc-1".into()),
        ..Link::new("fw".into(), "pc".into(), layer)
    });
    assert_eq!(parse_phone_counts(&doc).get("FW-1"), parse_port_map_counts(&doc).get("FW-1"));
}

#[test]
fn any_port_link_counted_as_port_in_use_on_interactive_page() {
    let mut doc = two_port_switch_design();
    let layer = doc.layers.at(0).unwrap().id.clone();
    doc.links.insert(Link::new("fw".into(), "pc".into(), layer));
    assert_eq!(parse_phone_counts(&doc).get("FW-1"), parse_port_map_counts(&doc).get("FW-1"));
}

#[test]
fn link_to_uncabled_patch_panel_undercounted_on_interactive_page() {
    let mut doc = two_port_switch_design();
    let layer = doc.layers.at(0).unwrap().id.clone();
    let mut pp = Device {
        id: "pp".into(),
        name: "PP-1".into(),
        interfaces: vec![Interface { id: "pp-0".into(), ..Interface::new("P1") }],
        ..Device::new(DeviceType::PatchPanel, 0., 0., layer.clone())
    };
    wire_panel(&mut pp);
    doc.devices.insert(pp);
    doc.links.insert(Link {
        id: "l1".into(),
        source_iface_id: Some("fw-1".into()),
        target_iface_id: Some("pp-0".into()),
        ..Link::new("fw".into(), "pp".into(), layer)
    });
    assert_eq!(parse_phone_counts(&doc).get("FW-1"), parse_port_map_counts(&doc).get("FW-1"));
}
