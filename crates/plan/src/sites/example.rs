//! Invented networks with many sites, for tests, measurements and pictures.

use nexmap_engine::topology::PARKED;
use nexmap_model::*;

/// Names of the ten sites, the first two the head office and the recovery site.
pub const SITES: [&str; 10] = [
    "Head office",
    "Recovery site",
    "Alderwick",
    "Brantmere",
    "Corven Hill",
    "Dunmoor",
    "Eastlow",
    "Fenwater",
    "Garrow Cross",
    "Hollin Bay",
];

struct Pen {
    document: Document,
    layer: Id,
}

impl Pen {
    fn new(name: &str) -> Self {
        let document = Document::new(name);
        let layer = document.layers.at(0).map(|l| l.id.clone()).unwrap_or_default();
        Self { document, layer }
    }

    fn site(&mut self, id: &str, name: &str) -> Id {
        let place = Location { id: id.into(), ..Location::new(name, LocationKind::Site) };
        let id = place.id.clone();
        self.document.locations.insert(place);
        id
    }

    fn device(&mut self, kind: DeviceType, name: &str, place: Option<&Id>, address: Option<String>) {
        let mut d = Device::new(kind, 0., 0., self.layer.clone());
        d.id = name.into();
        d.name = name.into();
        d.location_id = place.cloned();
        d.management_ip = address;
        self.document.devices.insert(d);
    }

    fn link(&mut self, a: &str, b: &str, speed: &str) {
        let mut l = Link::new(a.into(), b.into(), self.layer.clone());
        l.id = format!("{a}={b}").into();
        l.bandwidth = Some(speed.into());
        self.document.links.insert(l);
    }
}

/// A head office, a recovery site and eight branches, joined through two providers: 90
/// devices and 130 links on the diagram, drawn in rows with the sites mixed up, and two
/// racks with 30 devices.
pub fn enterprise() -> Document {
    use DeviceType::*;
    let mut pen = Pen::new("Ten sites");
    pen.device(Isp, "North Carrier", None, None);
    pen.device(Isp, "South Carrier", None, None);
    for (n, name) in SITES.iter().enumerate() {
        let site = pen.site(&format!("site-{n}"), name);
        let net = n + 1;
        pen.document.subnets.insert(Subnet {
            id: format!("net-{n}").into(),
            name: Some((*name).into()),
            gateway: Some(format!("10.{net}.0.1")),
            ..Subnet::new(format!("10.{net}.0.0/24"))
        });
        let short = match n {
            0 => "ho".to_owned(),
            1 => "rs".to_owned(),
            _ => format!("b{}", n - 1),
        };
        let kinds: Vec<(DeviceType, &str)> = match n {
            0 => vec![
                (Firewall, "fw1"),
                (Firewall, "fw2"),
                (Switch, "core1"),
                (Switch, "core2"),
                (Switch, "acc1"),
                (Switch, "acc2"),
                (Switch, "acc3"),
                (Switch, "acc4"),
                (Server, "app1"),
                (Server, "app2"),
                (Server, "db1"),
                (Server, "db2"),
                (AccessPoint, "ap1"),
                (AccessPoint, "ap2"),
                (WirelessController, "wlc"),
                (Monitoring, "watch"),
            ],
            1 => vec![
                (Firewall, "fw1"),
                (Switch, "core1"),
                (Switch, "core2"),
                (Server, "app1"),
                (Server, "app2"),
                (Server, "db1"),
                (Server, "db2"),
                (Nas, "copy"),
            ],
            _ => vec![
                (Firewall, "fw1"),
                (Switch, "sw1"),
                (Switch, "sw2"),
                (AccessPoint, "ap1"),
                (AccessPoint, "ap2"),
                (Server, "local"),
                (Printer, "print"),
                (Camera, "cam"),
            ],
        };
        for (i, (kind, role)) in kinds.into_iter().enumerate() {
            pen.device(kind, &format!("{short}-{role}"), Some(&site), Some(format!("10.{net}.0.{}", i + 1)));
        }
        let mut join = |pairs: &[(&str, &str)], speed: &str| {
            for (a, b) in pairs {
                pen.link(&format!("{short}-{a}"), &format!("{short}-{b}"), speed);
            }
        };
        match n {
            0 => {
                join(&[("fw1", "fw2"), ("core1", "core2")], "10G");
                join(&[("fw1", "core1"), ("fw1", "core2"), ("fw2", "core1"), ("fw2", "core2")], "10G");
                for far in ["acc1", "acc2", "acc3", "acc4", "app1", "app2", "db1", "db2"] {
                    join(&[("core1", far), ("core2", far)], "10G");
                }
                join(&[("acc1", "ap1"), ("acc2", "ap2"), ("core1", "wlc"), ("core2", "watch")], "1G");
                pen.link("ho-fw1", "North Carrier", "1G");
                pen.link("ho-fw2", "South Carrier", "1G");
            }
            1 => {
                join(&[("fw1", "core1"), ("fw1", "core2"), ("core1", "core2")], "10G");
                for far in ["app1", "app2", "db1", "db2", "copy"] {
                    join(&[("core1", far), ("core2", far)], "10G");
                }
                pen.link("rs-fw1", "North Carrier", "1G");
                pen.link("rs-fw1", "South Carrier", "1G");
                pen.link("ho-core1", "rs-core1", "10G");
                pen.link("ho-core2", "rs-core2", "10G");
            }
            _ => {
                join(&[("fw1", "sw1"), ("fw1", "sw2"), ("sw1", "sw2")], "1G");
                join(&[("sw1", "ap1"), ("sw2", "ap2"), ("sw1", "local"), ("sw1", "print")], "1G");
                join(&[("sw2", "cam")], "100M");
                pen.link(&format!("{short}-fw1"), "North Carrier", "500M");
                pen.link(&format!("{short}-fw1"), "South Carrier", "200M");
                if n < 7 {
                    pen.link(&format!("{short}-fw1"), "ho-fw1", "100M");
                }
            }
        }
    }
    racks(&mut pen);
    let mut document = pen.document;
    crate::layout::auto_layout(&mut document, None);
    document
}

/// Fifteen things in a rack of the head office, and fifteen at the recovery site.
fn racks(pen: &mut Pen) {
    use DeviceType::*;
    for (n, name) in ["Rack A1", "Rack B1"].into_iter().enumerate() {
        let id = Id::from(format!("rack-{n}").as_str());
        let site = Id::from(format!("site-{n}").as_str());
        pen.document.racks.insert(nexmap_model::Rack {
            id: id.clone(),
            location_id: Some(site),
            ..nexmap_model::Rack::new(name, 42)
        });
        let gear: [(DeviceType, &str, i32, i32); 15] = [
            (PatchPanel, "Panel 1", 42, 1),
            (Generic, "Cable manager 1", 41, 1),
            (PatchPanel, "Panel 2", 40, 1),
            (Generic, "Cable manager 2", 39, 1),
            (Switch, "Rack switch 1", 38, 1),
            (Switch, "Rack switch 2", 37, 1),
            (Generic, "Cable manager 3", 36, 1),
            (Server, "Host 1", 30, 2),
            (Server, "Host 2", 28, 2),
            (Server, "Host 3", 26, 2),
            (Generic, "Shelf", 20, 1),
            (Generic, "Blank panel", 19, 1),
            (Ups, "Power strip A", 6, 1),
            (Ups, "Power strip B", 5, 1),
            (Ups, "UPS", 1, 3),
        ];
        for (kind, label, ru, span) in gear {
            let mut d = Device::new(kind.clone(), PARKED, PARKED, pen.layer.clone());
            d.id = format!("rack-{n}-{label}").into();
            d.name = format!("{} {label}", if n == 0 { "A1" } else { "B1" });
            (d.rack_id, d.ru, d.ru_span) = (Some(id.clone()), Some(ru), Some(span));
            if label.starts_with("Cable manager") {
                d.rack_accessory = Some(RackAccessory::CableManager);
            }
            if matches!(kind, Switch | Server) {
                d.interfaces = (1..=4)
                    .map(|i| Interface { id: format!("p{i}").into(), ..Interface::new(format!("eth{i}")) })
                    .collect();
            }
            pen.document.devices.insert(d);
        }
        let end =
            |label: &str| PortRef { device_id: format!("rack-{n}-{label}").into(), iface_id: "p1".into() };
        let mut cable = RackCable::new(end("Rack switch 1"), end("Host 1"), "#2563eb");
        cable.id = format!("cable-{n}").into();
        pen.document.rack_cables.insert(cable);
    }
}

/// Any number of sites with any number of devices each, all joined through the first,
/// drawn on one grid with the sites mixed up.
pub fn many(sites: usize, each: usize) -> Document {
    use DeviceType::*;
    let kinds = [Firewall, Switch, Switch, Server, EndUser, Printer, IpPhone, Camera];
    let mut pen = Pen::new("Many sites");
    for s in 0..sites {
        let site = pen.site(&format!("s{s}"), &format!("Site {}", s + 1));
        for i in 0..each {
            let name = format!("s{s}-{i}");
            let address = format!("10.{}.{}.{}", s + 1, i / 250, i % 250 + 1);
            pen.device(kinds[if i < 3 { i } else { 3 + i % 5 }].clone(), &name, Some(&site), Some(address));
            if i > 0 {
                pen.link(&name, &format!("s{s}-{}", if i < 3 { 0 } else { 1 + i % 2 }), "1G");
            }
            if i > 2 && i % 3 == 0 {
                pen.link(&name, &format!("s{s}-{}", 1 + (i + 1) % 2), "1G");
            }
        }
        if s > 0 {
            pen.link(&format!("s{s}-0"), "s0-0", "1G");
            pen.link(&format!("s{s}-0"), "s0-1", "500M");
        }
    }
    let mut document = pen.document;
    let wide = ((sites * each) as f64).sqrt().ceil() as usize;
    let ids: Vec<Id> = document.devices.ids().cloned().collect();
    for (n, id) in ids.iter().enumerate() {
        // One of each site in turn.
        let at = n % each.max(1) * sites + n / each.max(1);
        document.devices.update(id.as_str(), |d| {
            (d.x, d.y) = ((at % wide) as f64 * 160., (at / wide) as f64 * 160.);
        });
    }
    document
}
