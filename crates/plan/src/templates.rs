//! Ready-made starting points: small, complete networks with addresses, VLANs,
//! ports and gateways filled in, so each one passes validation as it stands.
//!
//! All names are invented and public addresses come from the documentation ranges.

use std::collections::{HashMap, HashSet};

use nexmap_engine::ip::{Cidr, parse_host};
use nexmap_model::*;

use crate::clone::Clipboard;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    Home,
    Office,
    DataCentre,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Self::Home => "Home and small office",
            Self::Office => "Office and sites",
            Self::DataCentre => "Data centre and cloud",
        }
    }
}

/// One starting point, for a chooser.
pub struct Template {
    /// Stays the same between versions.
    pub key: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub category: Category,
    draw: fn(&mut Sketch),
}

/// Every template, in the order to show them.
pub static TEMPLATES: &[Template] = &[
    Template {
        key: "home",
        name: "Home network",
        description: "One router with wired and Wi-Fi devices.",
        category: Category::Home,
        draw: home,
    },
    Template {
        key: "shop",
        name: "Small shop",
        description: "A router with a till, two computers, a printer, a camera and Wi-Fi. No addresses, no VLANs.",
        category: Category::Home,
        draw: shop,
    },
    Template {
        key: "home-lab",
        name: "Home lab",
        description: "Firewall, managed switch and a virtual machine host, with home and lab kept apart.",
        category: Category::Home,
        draw: home_lab,
    },
    Template {
        key: "small-office",
        name: "Small office",
        description: "One switch carrying staff, voice and guest VLANs behind a firewall.",
        category: Category::Home,
        draw: small_office,
    },
    Template {
        key: "redundant-office",
        name: "Redundant office",
        description: "Two providers, firewalls and core switches, so any one of them can fail.",
        category: Category::Office,
        draw: redundant_office,
    },
    Template {
        key: "campus",
        name: "Three-tier campus",
        description: "Core, distribution and access switches for two buildings.",
        category: Category::Office,
        draw: campus,
    },
    Template {
        key: "hub-and-spoke",
        name: "Head office and branches",
        description: "Three branch sites reaching head office over a carrier network.",
        category: Category::Office,
        draw: hub_and_spoke,
    },
    Template {
        key: "hotel-wifi",
        name: "Hotel Wi-Fi",
        description: "Controller-managed access points with guests kept away from the front desk.",
        category: Category::Office,
        draw: hotel_wifi,
    },
    Template {
        key: "cctv",
        name: "Cameras and doors",
        description: "Cameras, a recorder and door controllers on their own VLANs.",
        category: Category::Office,
        draw: cctv,
    },
    Template {
        key: "dmz",
        name: "Public services (DMZ)",
        description: "Web and mail servers between two firewalls, away from the internal network.",
        category: Category::DataCentre,
        draw: dmz,
    },
    Template {
        key: "leaf-spine",
        name: "Leaf and spine",
        description: "Two spines, four leaves and servers with two uplinks each.",
        category: Category::DataCentre,
        draw: leaf_spine,
    },
    Template {
        key: "three-tier-app",
        name: "Three-tier application",
        description: "Load balancers, web, application and database servers, two of each.",
        category: Category::DataCentre,
        draw: three_tier_app,
    },
    Template {
        key: "hybrid-cloud",
        name: "Office and cloud",
        description: "An office joined to a cloud network over a VPN.",
        category: Category::DataCentre,
        draw: hybrid_cloud,
    },
];

/// A new design from a template. `None` for a key that is not known.
pub fn build(key: &str) -> Option<Document> {
    let template = TEMPLATES.iter().find(|t| t.key == key)?;
    let mut sketch = Sketch::new(template.name);
    (template.draw)(&mut sketch);
    Some(sketch.doc)
}

/// Devices and ranges that still have the addresses of the template a design began with. They
/// are nobody's own, and look as if they were. Empty when most are changed.
pub fn example_addresses(doc: &Document) -> (Vec<Id>, Vec<Id>) {
    let bare = |a: &Option<String>| a.as_deref().and_then(parse_host);
    let own: Vec<(&Id, &DeviceType, std::net::IpAddr)> =
        doc.devices.iter().filter_map(|d| Some((&d.id, &d.device_type, bare(&d.management_ip)?))).collect();
    if own.len() < 3 {
        return Default::default();
    }
    let of = |template: &Template| {
        let first = build(template.key)?;
        let known: HashSet<(String, std::net::IpAddr)> = first
            .devices
            .iter()
            .filter_map(|d| Some((d.device_type.as_str().to_owned(), bare(&d.management_ip)?)))
            .collect();
        let same: Vec<Id> = own
            .iter()
            .filter(|(_, kind, ip)| known.contains(&(kind.as_str().to_owned(), *ip)))
            .map(|(id, ..)| (*id).clone())
            .collect();
        let ranges: HashSet<String> = first.subnets.iter().map(|s| s.cidr.clone()).collect();
        let subnets: Vec<Id> =
            doc.subnets.iter().filter(|s| ranges.contains(&s.cidr)).map(|s| s.id.clone()).collect();
        (same.len() > 2 && same.len() * 2 > own.len() && !subnets.is_empty()).then_some((same, subnets))
    };
    TEMPLATES.iter().filter_map(of).max_by_key(|(same, _)| same.len()).unwrap_or_default()
}

/// Takes them out, and the ranges with them. What somebody has typed over them stays.
pub fn take_out_examples(doc: &mut Document) {
    let (devices, subnets) = example_addresses(doc);
    let ranges: Vec<Cidr> =
        subnets.iter().filter_map(|id| Cidr::parse(&doc.subnets.get(id.as_str())?.cidr)).collect();
    let is_example = |a: &str| parse_host(a).is_some_and(|ip| ranges.iter().any(|r| r.contains(ip)));
    for id in devices {
        doc.devices.update(id.as_str(), |d| d.management_ip = None);
    }
    let ported: Vec<Id> = doc
        .devices
        .iter()
        .filter(|d| d.interfaces.iter().any(|p| p.ip.as_deref().is_some_and(is_example)))
        .map(|d| d.id.clone())
        .collect();
    for id in ported {
        doc.devices.update(id.as_str(), |d| {
            d.interfaces
                .iter_mut()
                .filter(|p| p.ip.as_deref().is_some_and(is_example))
                .for_each(|p| p.ip = None);
        });
    }
    for id in subnets {
        doc.subnets.remove(id.as_str());
    }
}

/// Adds a template to an open design, centred on a point, and returns what it added.
///
/// Addresses and VLANs are left out, because the design has its own plan for them,
/// and names that are taken move on to the next free one.
pub fn insert(doc: &mut Document, key: &str, centre: Point) -> Option<Vec<Id>> {
    let template = build(key)?;
    let all: HashSet<Id> = template.devices.ids().chain(template.objects.ids()).cloned().collect();
    let mut clip = Clipboard::copy(&template, &all);
    for device in &mut clip.devices {
        // Ports that exist only to hold a gateway address mean nothing without it.
        device.interfaces.retain(|p| p.ip.is_none());
        device.interfaces.iter_mut().for_each(|p| p.vlan = None);
    }
    for link in &mut clip.links {
        link.vlan = None;
        link.mode = None;
    }
    let from = clip.bounds()?.center();
    let snap = |v: f64| (v / 16.).round() * 16.;
    let offset = Point { x: snap(centre.x - from.x), y: snap(centre.y - from.y) };
    Some(clip.paste(doc, offset).ids)
}

/// Draws a template on a grid of columns and rows, looking things up by name.
///
/// Built only from the constants below, so a wrong name is a mistake in this file.
/// It is skipped rather than panicking, and the tests catch it.
struct Sketch {
    doc: Document,
    layer: Id,
    ids: HashMap<&'static str, Id>,
    /// Ports handed out so far, by device.
    ports: HashMap<&'static str, usize>,
    /// The place new devices are in.
    site: Option<Id>,
}

const COLUMN: f64 = 160.;
const ROW: f64 = 176.;
const LEFT: f64 = 96.;
const TOP: f64 = 96.;

impl Sketch {
    fn new(name: &str) -> Self {
        let doc = Document::new(name);
        let layer = doc.layers.at(0).map(|l| l.id.clone()).unwrap_or_default();
        Self { doc, layer, ids: HashMap::new(), ports: HashMap::new(), site: None }
    }

    fn id(&self, name: &str) -> Id {
        self.ids.get(name).cloned().unwrap_or_default()
    }

    fn edit(&mut self, name: &str, edit: impl FnOnce(&mut Device)) {
        let id = self.id(name);
        self.doc.devices.update(id.as_str(), edit);
    }

    /// A device at a column and row. An empty address means it has none.
    fn add(&mut self, kind: DeviceType, name: &'static str, column: f64, row: f64, address: &str) {
        let mut device = Device::new(kind, LEFT + column * COLUMN, TOP + row * ROW, self.layer.clone());
        device.name = name.into();
        device.management_ip = (!address.is_empty()).then(|| address.into());
        device.location_id = self.site.clone();
        self.ids.insert(name, device.id.clone());
        self.doc.devices.insert(device);
    }

    fn role(&mut self, role: &str, names: &[&str]) {
        for name in names {
            self.edit(name, |d| d.role = Some(role.into()));
        }
    }

    /// A cable of which nothing more is said.
    fn plain(&mut self, from: &str, to: &str) {
        self.doc.links.insert(Link::new(self.id(from), self.id(to), self.layer.clone()));
    }

    /// Starts a site. Devices added after it are there.
    fn site(&mut self, name: &str) {
        let site = Location::new(name, LocationKind::Site);
        self.site = Some(site.id.clone());
        self.doc.locations.insert(site);
    }

    /// A labelled area from one grid place to another, both included. It ends below
    /// the name and address written under its last row.
    fn zone(&mut self, label: &str, colour: &str, from: (f64, f64), to: (f64, f64)) {
        let bounds = Rect {
            x: LEFT + from.0 * COLUMN - 48.,
            y: TOP + from.1 * ROW - 72.,
            width: (to.0 - from.0) * COLUMN + DEVICE_WIDTH + 96.,
            height: (to.1 - from.1) * ROW + DEVICE_HEIGHT + 134.,
        };
        let mut zone = CanvasObject::shape(bounds, ShapeKind::Rect, self.layer.clone());
        zone.z = Some(-10.);
        zone.content = ObjectContent::Shape {
            shape: ShapeKind::Rect,
            label: Some(label.into()),
            fill: Some(format!("{colour}14")),
            stroke: Some(colour.into()),
        };
        self.doc.objects.insert(zone);
    }

    /// A subnet whose first address is the gateway, held by a device. A VLAN of 0
    /// means it is not tagged.
    fn network(&mut self, vlan: u16, name: &str, range: &str, gateway: &str) {
        let Some(cidr) = Cidr::parse(range) else { return };
        let first = cidr.hosts().first;
        let mut subnet = Subnet::new(range);
        subnet.name = Some(name.into());
        subnet.gateway = Some(first.to_string());
        subnet.vlan_id = (vlan > 0).then_some(vlan.into());
        self.doc.subnets.insert(subnet);
        if vlan > 0 {
            self.doc.vlans.insert(Vlan::new(vlan.into(), name));
        }
        self.edit(gateway, |d| {
            if d.management_ip.as_deref().and_then(parse_host) != Some(first) {
                let port = if vlan > 0 { format!("Vlan{vlan}") } else { format!("{name} gateway") };
                d.interfaces.push(Interface {
                    id: Id::new(),
                    ip: Some(format!("{first}/{}", cidr.prefix())),
                    vlan: (vlan > 0).then_some(vlan),
                    ..Interface::new(port)
                });
            }
        });
    }

    /// The next free port on a device, named the way its kind of gear does.
    fn port(&mut self, name: &'static str, vlan: Option<u16>, address: Option<String>) -> Option<Id> {
        let used = self.ports.entry(name).or_insert(0);
        *used += 1;
        let number = *used;
        let id = Id::new();
        let port = id.clone();
        let device = self.id(name);
        self.doc.devices.update(device.as_str(), |d| {
            let (label, tag) = match d.device_type {
                DeviceType::Switch => (format!("Gi1/0/{number}"), vlan),
                DeviceType::Router | DeviceType::Firewall => (format!("Gi0/{number}"), None),
                _ => (format!("eth{}", number - 1), None),
            };
            d.interfaces.push(Interface { id: port, vlan: tag, ip: address, ..Interface::new(label) });
        })?;
        Some(id)
    }

    /// A cable. No VLANs is a plain link, one an access link, several a trunk.
    fn wire(&mut self, a: &'static str, b: &'static str, speed: &str, vlans: &[u16]) {
        let access = if let [vlan] = vlans { Some(*vlan) } else { None };
        let mut link = Link::new(self.id(a), self.id(b), self.layer.clone());
        link.source_iface_id = self.port(a, access, None);
        link.target_iface_id = self.port(b, access, None);
        link.bandwidth = Some(speed.into());
        link.link_type = Some("Ethernet".into());
        if !vlans.is_empty() {
            link.mode = Some(if access.is_some() { LinkMode::Access } else { LinkMode::Trunk });
            link.vlan = Some(vlans.iter().map(u16::to_string).collect::<Vec<_>>().join(","));
        }
        link.arrow = Some(Arrow::None);
        self.doc.links.insert(link);
    }

    fn wires(&mut self, hub: &'static str, to: &[&'static str], speed: &str, vlans: &[u16]) {
        to.iter().for_each(|name| self.wire(hub, name, speed, vlans));
    }

    /// Wi-Fi clients of an access point. A VLAN of 0 means none.
    fn wifi(&mut self, access_point: &'static str, clients: &[&str], vlan: u16) {
        for client in clients {
            let mut link = Link::new(self.id(access_point), self.id(client), self.layer.clone());
            link.link_type = Some("Wi-Fi".into());
            link.style = Some(LineStyle::Dashed);
            link.arrow = Some(Arrow::None);
            if vlan > 0 {
                link.mode = Some(LinkMode::Access);
                link.vlan = Some(vlan.to_string());
            }
            self.doc.links.insert(link);
        }
    }

    /// A line from a provider, with the public address it gives the edge device. The
    /// provider's end is the first address in the range.
    fn internet(&mut self, provider: &'static str, edge: &'static str, address: &str) {
        let Some((cidr, ip)) = Cidr::parse(address).zip(parse_host(address)) else { return };
        let mut subnet = Subnet::new(cidr.to_string());
        subnet.name = Some(format!("{provider} line"));
        subnet.gateway = Some(cidr.hosts().first.to_string());
        self.doc.subnets.insert(subnet);
        let mut link = Link::new(self.id(provider), self.id(edge), self.layer.clone());
        link.target_iface_id = self.port(edge, None, Some(format!("{ip}/{}", cidr.prefix())));
        link.bandwidth = Some("1G".into());
        link.link_type = Some("Fibre".into());
        link.arrow = Some(Arrow::None);
        self.doc.links.insert(link);
    }
}

use DeviceType as T;

const BLUE: &str = "#2a6fd6";
const GREEN: &str = "#00916a";
const AMBER: &str = "#dd9000";
const PINK: &str = "#c86fa6";

fn home(s: &mut Sketch) {
    s.add(T::Isp, "Internet", 2., 0., "");
    s.add(T::Router, "Home router", 2., 1., "192.168.1.1");
    s.add(T::AccessPoint, "Landing Wi-Fi", 0.5, 2., "192.168.1.2");
    s.add(T::EndUser, "Living room TV", 2., 2., "192.168.1.20");
    s.add(T::Nas, "Family NAS", 3., 2., "192.168.1.10");
    s.add(T::Printer, "Printer", 4., 2., "192.168.1.11");
    s.add(T::Laptop, "Laptop", 0., 3., "192.168.1.21");
    s.add(T::Mobile, "Phone", 1., 3., "192.168.1.22");
    s.internet("Internet", "Home router", "203.0.113.2/30");
    s.network(0, "Home", "192.168.1.0/24", "Home router");
    s.wires("Home router", &["Landing Wi-Fi", "Living room TV", "Family NAS", "Printer"], "1G", &[]);
    s.wifi("Landing Wi-Fi", &["Laptop", "Phone"], 0);
}

/// For whoever has never seen an address: only what stands there, by the names it has there.
fn shop(s: &mut Sketch) {
    s.add(T::Isp, "Internet", 2.5, 0., "");
    s.add(T::Router, "Router", 2.5, 1., "");
    s.add(T::PointOfSale, "Till", 0., 2., "");
    s.add(T::EndUser, "Office computer", 1., 2., "");
    s.add(T::EndUser, "Back room computer", 2., 2., "");
    s.add(T::Printer, "Printer", 3., 2., "");
    s.add(T::Camera, "Camera", 4., 2., "");
    s.add(T::AccessPoint, "Wi-Fi", 5., 2., "");
    s.plain("Internet", "Router");
    for name in ["Till", "Office computer", "Back room computer", "Printer", "Camera", "Wi-Fi"] {
        s.plain("Router", name);
    }
}

fn home_lab(s: &mut Sketch) {
    s.add(T::Isp, "Internet", 2., 0., "");
    s.add(T::Firewall, "FW-1", 2., 1., "192.168.99.1");
    s.add(T::Switch, "SW-1", 2., 2., "192.168.99.2");
    s.add(T::Server, "VM host", 0.5, 3., "192.168.99.10");
    s.add(T::Nas, "NAS", 2., 3., "192.168.20.10");
    s.add(T::AccessPoint, "AP-1", 3.5, 3., "192.168.99.3");
    s.add(T::Vm, "Media server", 0., 4., "192.168.20.21");
    s.add(T::Vm, "Git server", 1., 4., "192.168.20.22");
    s.add(T::Laptop, "Laptop", 3., 4., "192.168.10.20");
    s.add(T::Mobile, "Phone", 4., 4., "192.168.10.21");
    s.internet("Internet", "FW-1", "203.0.113.2/30");
    s.network(10, "Home", "192.168.10.0/24", "FW-1");
    s.network(20, "Lab", "192.168.20.0/24", "FW-1");
    s.network(99, "Management", "192.168.99.0/24", "FW-1");
    s.wire("FW-1", "SW-1", "1G", &[10, 20, 99]);
    s.wire("SW-1", "VM host", "10G", &[20, 99]);
    s.wire("SW-1", "NAS", "10G", &[20]);
    s.wire("SW-1", "AP-1", "1G", &[10, 99]);
    s.wires("VM host", &["Media server", "Git server"], "10G", &[20]);
    s.wifi("AP-1", &["Laptop", "Phone"], 10);
}

fn small_office(s: &mut Sketch) {
    s.add(T::Isp, "Internet", 2.5, 0., "");
    s.add(T::Firewall, "FW-1", 2.5, 1., "10.10.99.1");
    s.add(T::Switch, "SW-1", 2.5, 2., "10.10.99.2");
    s.add(T::EndUser, "PC-1", 0., 3., "10.10.10.21");
    s.add(T::EndUser, "PC-2", 1., 3., "10.10.10.22");
    s.add(T::Printer, "Printer", 2., 3., "10.10.10.10");
    s.add(T::IpPhone, "Phone-1", 3., 3., "10.10.20.21");
    s.add(T::Nas, "File store", 4., 3., "10.10.10.5");
    s.add(T::AccessPoint, "AP-1", 5., 3., "10.10.99.3");
    s.add(T::Laptop, "Laptop-1", 4.5, 4., "10.10.10.23");
    s.add(T::Mobile, "Guest phone", 5.5, 4., "10.10.30.21");
    s.internet("Internet", "FW-1", "203.0.113.2/30");
    s.network(10, "Staff", "10.10.10.0/24", "FW-1");
    s.network(20, "Voice", "10.10.20.0/24", "FW-1");
    s.network(30, "Guests", "10.10.30.0/24", "FW-1");
    s.network(99, "Management", "10.10.99.0/24", "FW-1");
    s.wire("FW-1", "SW-1", "1G", &[10, 20, 30, 99]);
    s.wires("SW-1", &["PC-1", "PC-2", "Printer"], "1G", &[10]);
    s.wire("SW-1", "Phone-1", "1G", &[20]);
    s.wire("SW-1", "File store", "1G", &[10]);
    s.wire("SW-1", "AP-1", "1G", &[10, 30, 99]);
    s.wifi("AP-1", &["Laptop-1"], 10);
    s.wifi("AP-1", &["Guest phone"], 30);
}

fn redundant_office(s: &mut Sketch) {
    s.add(T::Isp, "Provider A", 1.5, 0., "");
    s.add(T::Isp, "Provider B", 3.5, 0., "");
    s.add(T::Firewall, "FW-1", 1.5, 1., "10.20.99.2");
    s.add(T::Firewall, "FW-2", 3.5, 1., "10.20.99.3");
    s.add(T::Switch, "CORE-1", 1.5, 2., "10.20.99.1");
    s.add(T::Switch, "CORE-2", 3.5, 2., "10.20.99.4");
    s.add(T::Switch, "ACC-1", 0.5, 3., "10.20.99.11");
    s.add(T::Switch, "ACC-2", 2.5, 3., "10.20.99.12");
    s.add(T::Server, "File server", 4.5, 3., "10.20.40.10");
    s.add(T::EndUser, "PC-1", 0., 4., "10.20.10.21");
    s.add(T::IpPhone, "Phone-1", 1., 4., "10.20.20.21");
    s.add(T::EndUser, "PC-2", 2., 4., "10.20.10.22");
    s.add(T::IpPhone, "Phone-2", 3., 4., "10.20.20.22");
    s.role("Core L3 switch", &["CORE-1", "CORE-2"]);
    s.role("Access switch", &["ACC-1", "ACC-2"]);
    s.internet("Provider A", "FW-1", "203.0.113.2/30");
    s.internet("Provider B", "FW-2", "198.51.100.2/30");
    s.network(10, "Staff", "10.20.10.0/24", "CORE-1");
    s.network(20, "Voice", "10.20.20.0/24", "CORE-1");
    s.network(40, "Servers", "10.20.40.0/24", "CORE-1");
    s.network(99, "Management", "10.20.99.0/24", "CORE-1");
    s.wire("FW-1", "FW-2", "1G", &[99]);
    s.wires("FW-1", &["CORE-1", "CORE-2"], "10G", &[99]);
    s.wires("FW-2", &["CORE-1", "CORE-2"], "10G", &[99]);
    s.wire("CORE-1", "CORE-2", "40G", &[10, 20, 40, 99]);
    for core in ["CORE-1", "CORE-2"] {
        s.wires(core, &["ACC-1", "ACC-2"], "10G", &[10, 20, 99]);
        s.wire(core, "File server", "10G", &[40]);
    }
    s.wire("ACC-1", "PC-1", "1G", &[10]);
    s.wire("ACC-1", "Phone-1", "1G", &[20]);
    s.wire("ACC-2", "PC-2", "1G", &[10]);
    s.wire("ACC-2", "Phone-2", "1G", &[20]);
}

fn campus(s: &mut Sketch) {
    s.add(T::Isp, "Internet", 3., 0., "");
    s.add(T::Firewall, "Edge firewall", 3., 1., "10.30.99.5");
    s.add(T::Switch, "Core-1", 2., 2., "10.30.99.1");
    s.add(T::Switch, "Core-2", 4., 2., "10.30.99.2");
    s.role("Core L3 switch", &["Core-1", "Core-2"]);
    s.internet("Internet", "Edge firewall", "203.0.113.2/30");
    s.network(10, "North building", "10.30.10.0/24", "Core-1");
    s.network(20, "South building", "10.30.20.0/24", "Core-1");
    s.network(99, "Management", "10.30.99.0/24", "Core-1");
    s.wires("Edge firewall", &["Core-1", "Core-2"], "10G", &[99]);
    s.wire("Core-1", "Core-2", "100G", &[10, 20, 99]);

    s.add(T::Switch, "North-Dist-1", 0.5, 3., "10.30.99.11");
    s.add(T::Switch, "North-Dist-2", 1.5, 3., "10.30.99.12");
    s.add(T::Switch, "South-Dist-1", 4.5, 3., "10.30.99.21");
    s.add(T::Switch, "South-Dist-2", 5.5, 3., "10.30.99.22");
    s.role("Distribution switch", &["North-Dist-1", "North-Dist-2", "South-Dist-1", "South-Dist-2"]);
    s.add(T::Switch, "North-Floor-1", 0., 4., "10.30.99.31");
    s.add(T::Switch, "North-Floor-2", 2., 4., "10.30.99.32");
    s.add(T::Switch, "South-Floor-1", 4., 4., "10.30.99.41");
    s.add(T::Switch, "South-Floor-2", 6., 4., "10.30.99.42");
    s.role("Access switch", &["North-Floor-1", "North-Floor-2", "South-Floor-1", "South-Floor-2"]);
    s.add(T::EndUser, "North PC-1", 0., 5., "10.30.10.21");
    s.add(T::EndUser, "North PC-2", 2., 5., "10.30.10.22");
    s.add(T::EndUser, "South PC-1", 4., 5., "10.30.20.21");
    s.add(T::EndUser, "South PC-2", 6., 5., "10.30.20.22");
    for core in ["Core-1", "Core-2"] {
        s.wires(core, &["North-Dist-1", "North-Dist-2"], "40G", &[10, 99]);
        s.wires(core, &["South-Dist-1", "South-Dist-2"], "40G", &[20, 99]);
    }
    for dist in ["North-Dist-1", "North-Dist-2"] {
        s.wires(dist, &["North-Floor-1", "North-Floor-2"], "10G", &[10, 99]);
    }
    for dist in ["South-Dist-1", "South-Dist-2"] {
        s.wires(dist, &["South-Floor-1", "South-Floor-2"], "10G", &[20, 99]);
    }
    s.wire("North-Floor-1", "North PC-1", "1G", &[10]);
    s.wire("North-Floor-2", "North PC-2", "1G", &[10]);
    s.wire("South-Floor-1", "South PC-1", "1G", &[20]);
    s.wire("South-Floor-2", "South PC-2", "1G", &[20]);
    s.zone("North building", BLUE, (0., 3.), (2., 5.));
    s.zone("South building", GREEN, (4., 3.), (6., 5.));
}

fn hub_and_spoke(s: &mut Sketch) {
    s.add(T::Cloud, "Carrier network", 2.5, 2., "");
    s.site("Head office");
    s.add(T::Server, "HQ server", 1.5, 0., "10.40.0.10");
    s.add(T::Switch, "HQ switch", 2.5, 0., "10.40.0.2");
    s.add(T::EndUser, "HQ PC", 3.5, 0., "10.40.0.21");
    s.add(T::Router, "HQ router", 2.5, 1., "10.40.0.1");
    s.network(0, "Head office", "10.40.0.0/24", "HQ router");
    s.wires("HQ switch", &["HQ router", "HQ server", "HQ PC"], "1G", &[]);
    s.zone("Head office", BLUE, (1.5, 0.), (3.5, 1.));

    let branches = [
        ("Harbour", 0., ["Harbour router", "Harbour switch", "Harbour PC"], "10.41.0"),
        ("Hillside", 2.5, ["Hillside router", "Hillside switch", "Hillside PC"], "10.42.0"),
        ("Riverside", 5., ["Riverside router", "Riverside switch", "Riverside PC"], "10.43.0"),
    ];
    for (site, column, [router, switch, pc], net) in branches {
        s.site(site);
        s.add(T::Router, router, column, 3., &format!("{net}.1"));
        s.add(T::Switch, switch, column, 4., &format!("{net}.2"));
        s.add(T::EndUser, pc, column, 5., &format!("{net}.21"));
        s.network(0, site, &format!("{net}.0/24"), router);
        s.wire(router, switch, "1G", &[]);
        s.wire(switch, pc, "1G", &[]);
        s.zone(site, GREEN, (column, 3.), (column, 5.));
    }
    s.network(0, "Carrier links", "172.16.0.0/29", "HQ router");
    s.wire("HQ router", "Carrier network", "500M", &[]);
    for ((_, _, [router, ..], _), host) in branches.into_iter().zip(2..) {
        s.wire("Carrier network", router, "100M", &[]);
        // The port just used is the one facing the carrier.
        s.edit(router, |d| {
            if let Some(port) = d.interfaces.last_mut() {
                port.ip = Some(format!("172.16.0.{host}/29"));
            }
        });
    }
}

fn hotel_wifi(s: &mut Sketch) {
    s.add(T::Isp, "Internet", 2.5, 0., "");
    s.add(T::Firewall, "FW-1", 2.5, 1., "10.50.99.1");
    s.add(T::Switch, "PoE switch", 2.5, 2., "10.50.99.2");
    s.add(T::WirelessController, "Wi-Fi controller", 4., 2., "10.50.99.5");
    s.add(T::EndUser, "Front desk PC", 0., 3., "10.50.10.21");
    s.add(T::Printer, "Front desk printer", 1., 3., "10.50.10.10");
    s.add(T::AccessPoint, "AP Lobby", 2., 3., "10.50.99.11");
    s.add(T::AccessPoint, "AP Floor 1", 3.5, 3., "10.50.99.12");
    s.add(T::AccessPoint, "AP Floor 2", 5., 3., "10.50.99.13");
    s.add(T::Mobile, "Staff tablet", 1.5, 4., "10.50.10.31");
    s.edit("Staff tablet", |d| d.look = Some("tablet".into()));
    s.add(T::Mobile, "Guest phone", 2.5, 4., "10.50.100.21");
    s.add(T::Laptop, "Guest laptop 1", 3.5, 4., "10.50.100.22");
    s.add(T::Laptop, "Guest laptop 2", 5., 4., "10.50.100.23");
    s.internet("Internet", "FW-1", "203.0.113.2/30");
    s.network(10, "Front desk", "10.50.10.0/24", "FW-1");
    s.network(99, "Management", "10.50.99.0/24", "FW-1");
    s.network(100, "Guests", "10.50.100.0/22", "FW-1");
    s.wire("FW-1", "PoE switch", "1G", &[10, 99, 100]);
    s.wire("PoE switch", "Wi-Fi controller", "1G", &[99]);
    s.wires("PoE switch", &["Front desk PC", "Front desk printer"], "1G", &[10]);
    s.wire("PoE switch", "AP Lobby", "1G", &[10, 99, 100]);
    s.wires("PoE switch", &["AP Floor 1", "AP Floor 2"], "1G", &[99, 100]);
    s.wifi("AP Lobby", &["Staff tablet"], 10);
    s.wifi("AP Lobby", &["Guest phone"], 100);
    s.wifi("AP Floor 1", &["Guest laptop 1"], 100);
    s.wifi("AP Floor 2", &["Guest laptop 2"], 100);
}

fn cctv(s: &mut Sketch) {
    s.add(T::Router, "Site router", 2.5, 0., "10.60.99.1");
    s.add(T::Switch, "Security switch", 2.5, 1., "10.60.99.2");
    s.add(T::Server, "Video recorder", 1., 1., "10.60.30.10");
    s.add(T::EndUser, "Guard station", 4., 1., "10.60.10.21");
    s.add(T::Camera, "Cam Gate", 0., 2., "10.60.30.21");
    s.add(T::Camera, "Cam Yard", 1., 2., "10.60.30.22");
    s.add(T::Camera, "Cam Loading bay", 2., 2., "10.60.30.23");
    s.add(T::Camera, "Cam Entrance", 3., 2., "10.60.30.24");
    s.add(T::Iot, "Front door", 4., 2., "10.60.40.21");
    s.add(T::Iot, "Stores door", 5., 2., "10.60.40.22");
    s.role("Camera", &["Cam Gate", "Cam Yard", "Cam Loading bay", "Cam Entrance"]);
    s.role("Door controller", &["Front door", "Stores door"]);
    s.network(10, "Guard room", "10.60.10.0/24", "Site router");
    s.network(30, "Cameras", "10.60.30.0/24", "Site router");
    s.network(40, "Doors", "10.60.40.0/24", "Site router");
    s.network(99, "Management", "10.60.99.0/24", "Site router");
    s.wire("Site router", "Security switch", "1G", &[10, 30, 40, 99]);
    s.wire("Security switch", "Video recorder", "1G", &[30]);
    s.wire("Security switch", "Guard station", "1G", &[10]);
    let cameras = ["Cam Gate", "Cam Yard", "Cam Loading bay", "Cam Entrance"];
    s.wires("Security switch", &cameras, "100M", &[30]);
    s.wires("Security switch", &["Front door", "Stores door"], "100M", &[40]);
    s.zone("Cameras", BLUE, (0., 2.), (3., 2.));
    s.zone("Doors", AMBER, (4., 2.), (5., 2.));
}

fn dmz(s: &mut Sketch) {
    s.add(T::Isp, "Internet", 2., 0., "");
    s.add(T::Firewall, "Outer firewall", 2., 1., "172.20.0.1");
    s.add(T::Switch, "DMZ switch", 2., 2., "172.20.0.2");
    s.add(T::Server, "Web server", 0., 3., "172.20.0.10");
    s.add(T::Server, "Mail relay", 1., 3., "172.20.0.11");
    s.add(T::Server, "DNS server", 3., 3., "172.20.0.12");
    s.add(T::Firewall, "Inner firewall", 2., 4., "10.70.0.1");
    s.add(T::Switch, "LAN switch", 2., 5., "10.70.0.2");
    s.add(T::Server, "File server", 0.5, 6., "10.70.0.10");
    s.add(T::EndUser, "PC-1", 2., 6., "10.70.0.21");
    s.add(T::EndUser, "PC-2", 3.5, 6., "10.70.0.22");
    s.internet("Internet", "Outer firewall", "203.0.113.2/29");
    s.network(0, "DMZ", "172.20.0.0/24", "Outer firewall");
    s.network(0, "Internal", "10.70.0.0/24", "Inner firewall");
    s.wire("Outer firewall", "DMZ switch", "1G", &[]);
    s.wires("DMZ switch", &["Mail relay", "Web server", "DNS server"], "1G", &[]);
    s.wire("DMZ switch", "Inner firewall", "1G", &[]);
    s.edit("Inner firewall", |d| {
        if let Some(port) = d.interfaces.last_mut() {
            port.ip = Some("172.20.0.3/24".into());
        }
    });
    s.wire("Inner firewall", "LAN switch", "1G", &[]);
    s.wires("LAN switch", &["File server", "PC-1", "PC-2"], "1G", &[]);
    s.zone("DMZ", AMBER, (0., 2.), (3., 3.));
    s.zone("Internal", GREEN, (0.5, 5.), (3.5, 6.));
}

fn leaf_spine(s: &mut Sketch) {
    s.add(T::Router, "Border router", 2.5, 0., "10.80.99.5");
    s.add(T::Switch, "Spine-1", 1.5, 1., "10.80.99.1");
    s.add(T::Switch, "Spine-2", 3.5, 1., "10.80.99.2");
    s.role("Spine L3 switch", &["Spine-1", "Spine-2"]);
    s.network(100, "Compute", "10.80.100.0/24", "Spine-1");
    s.network(110, "Storage", "10.80.110.0/24", "Spine-1");
    s.network(99, "Management", "10.80.99.0/24", "Spine-1");
    let leaves = ["Leaf-1", "Leaf-2", "Leaf-3", "Leaf-4"];
    for (name, (column, address)) in leaves.into_iter().zip([
        (0.5, "10.80.99.11"),
        (1.5, "10.80.99.12"),
        (3.5, "10.80.99.13"),
        (4.5, "10.80.99.14"),
    ]) {
        s.add(T::Switch, name, column, 2., address);
    }
    s.role("Leaf switch", &leaves);
    s.add(T::Server, "Compute-1", 0., 3., "10.80.100.11");
    s.add(T::Server, "Compute-2", 1., 3., "10.80.100.12");
    s.add(T::Server, "Compute-3", 2., 3., "10.80.100.13");
    s.add(T::Storage, "Storage-1", 3.5, 3., "10.80.110.11");
    s.add(T::Storage, "Storage-2", 4.5, 3., "10.80.110.12");
    for spine in ["Spine-1", "Spine-2"] {
        s.wire("Border router", spine, "100G", &[99]);
        s.wires(spine, &leaves, "100G", &[99, 100, 110]);
    }
    for leaf in ["Leaf-1", "Leaf-2"] {
        s.wires(leaf, &["Compute-1", "Compute-2", "Compute-3"], "25G", &[100]);
    }
    for leaf in ["Leaf-3", "Leaf-4"] {
        s.wires(leaf, &["Storage-1", "Storage-2"], "25G", &[110]);
    }
    s.zone("Compute rack", BLUE, (0., 2.), (2., 3.));
    s.zone("Storage rack", PINK, (3.5, 2.), (4.5, 3.));
}

fn three_tier_app(s: &mut Sketch) {
    s.add(T::Isp, "Internet", 2., 0., "");
    s.add(T::Firewall, "FW-1", 1., 1., "10.90.99.1");
    s.add(T::Firewall, "FW-2", 3., 1., "10.90.99.2");
    s.add(T::Switch, "SW-1", 1., 2., "10.90.99.11");
    s.add(T::Switch, "SW-2", 3., 2., "10.90.99.12");
    let servers = [
        (T::LoadBalancer, "LB-1", 0., 1., "10.90.10.5"),
        (T::LoadBalancer, "LB-2", 4., 1., "10.90.10.6"),
        (T::Server, "Web-1", 0., 3., "10.90.10.11"),
        (T::Server, "Web-2", 1., 3., "10.90.10.12"),
        (T::Server, "App-1", 3., 3., "10.90.20.11"),
        (T::Server, "App-2", 4., 3., "10.90.20.12"),
        (T::Server, "Database-1", 1.5, 4., "10.90.30.11"),
        (T::Server, "Database-2", 2.5, 4., "10.90.30.12"),
    ];
    s.network(10, "Web", "10.90.10.0/24", "FW-1");
    s.network(20, "Application", "10.90.20.0/24", "FW-1");
    s.network(30, "Database", "10.90.30.0/24", "FW-1");
    s.network(99, "Management", "10.90.99.0/24", "FW-1");
    s.internet("Internet", "FW-1", "203.0.113.2/30");
    s.internet("Internet", "FW-2", "198.51.100.2/30");
    let all = [10, 20, 30, 99];
    s.wire("FW-1", "FW-2", "10G", &[99]);
    s.wire("SW-1", "SW-2", "40G", &all);
    for firewall in ["FW-1", "FW-2"] {
        s.wires(firewall, &["SW-1", "SW-2"], "10G", &all);
    }
    for (kind, name, column, row, address) in servers {
        s.add(kind, name, column, row, address);
        // The third number of the address is the VLAN.
        let vlan = address.split('.').nth(2).and_then(|v| v.parse().ok()).unwrap_or(0);
        s.wire("SW-1", name, "10G", &[vlan]);
        s.wire("SW-2", name, "10G", &[vlan]);
    }
    s.role("Web server", &["Web-1", "Web-2"]);
    s.role("Application server", &["App-1", "App-2"]);
    s.role("Database server", &["Database-1", "Database-2"]);
    s.zone("Web", BLUE, (0., 3.), (1., 3.));
    s.zone("Application", GREEN, (3., 3.), (4., 3.));
    s.zone("Database", PINK, (1.5, 4.), (2.5, 4.));
}

fn hybrid_cloud(s: &mut Sketch) {
    s.site("Office");
    s.add(T::EndUser, "PC-1", 0., 2., "10.100.0.21");
    s.add(T::EndUser, "PC-2", 1., 2., "10.100.0.22");
    s.add(T::Server, "Directory server", 2., 2., "10.100.0.10");
    s.add(T::Switch, "Office switch", 1., 1., "10.100.0.2");
    s.add(T::Firewall, "Office firewall", 1., 0., "10.100.0.1");
    s.site = None;
    s.add(T::Isp, "Internet", 2.75, 0., "");
    s.site("Cloud region");
    s.add(T::VpnGateway, "Cloud VPN gateway", 4.5, 0., "10.200.0.1");
    s.add(T::Vpc, "Cloud network", 5.5, 0., "");
    s.add(T::CloudSubnet, "Private subnet", 5.5, 1., "");
    s.add(T::Kubernetes, "Kubernetes", 4.5, 2., "10.200.0.10");
    s.add(T::ManagedDb, "Managed database", 5.5, 2., "10.200.0.20");
    s.add(T::ObjectStorage, "Object storage", 6.5, 2., "10.200.0.30");
    s.network(0, "Office", "10.100.0.0/24", "Office firewall");
    s.network(0, "Cloud private", "10.200.0.0/24", "Cloud VPN gateway");
    s.internet("Internet", "Office firewall", "203.0.113.2/30");
    s.internet("Internet", "Cloud VPN gateway", "198.51.100.2/30");
    s.wire("Office firewall", "Office switch", "1G", &[]);
    s.wires("Office switch", &["PC-1", "PC-2", "Directory server"], "1G", &[]);
    let inside = [
        ("Cloud VPN gateway", "Cloud network"),
        ("Cloud network", "Private subnet"),
        ("Private subnet", "Kubernetes"),
        ("Private subnet", "Managed database"),
        ("Private subnet", "Object storage"),
    ];
    for (a, b) in inside {
        let mut link = Link::new(s.id(a), s.id(b), s.layer.clone());
        link.arrow = Some(Arrow::None);
        s.doc.links.insert(link);
    }
    s.zone("Office", BLUE, (0., 0.), (2., 2.));
    s.zone("Cloud region", GREEN, (4.5, 0.), (6.5, 2.));
}

#[cfg(test)]
mod tests {
    use nexmap_engine::{ip::CidrIndex, topology::is_addressable, validate};

    use super::*;
    use crate::{
        address::plan_addresses,
        nextext,
        reach::{Verdict, trace},
        resilience::plan_hardening,
        testing::ids,
    };

    fn each(check: impl Fn(&Template, &Document)) {
        for t in TEMPLATES {
            check(t, &build(t.key).unwrap());
        }
    }

    #[test]
    fn every_template_passes_validation_with_nothing_to_say() {
        each(|t, doc| assert_eq!(validate(doc), [], "{}", t.key));
    }

    #[test]
    fn everything_that_can_have_an_address_has_one() {
        each(|t, doc| {
            if t.key == "shop" {
                let bare = doc.subnets.is_empty() && doc.vlans.is_empty();
                assert!(bare && doc.devices.iter().all(|d| d.management_ip.is_none()));
                return;
            }
            assert!(plan_addresses(doc, None).is_empty(), "{}", t.key);
            assert!(!doc.subnets.is_empty() && doc.devices.iter().any(|d| is_addressable(&d.device_type)));
        });
    }

    #[test]
    fn the_addresses_of_an_example_can_be_taken_out_and_ones_own_stay() {
        each(|t, doc| {
            let mut doc = doc.clone();
            if t.key == "shop" {
                assert_eq!(example_addresses(&doc), Default::default());
                return;
            }
            let last = doc.devices.iter().rfind(|d| d.management_ip.is_some()).unwrap().id.clone();
            doc.devices.update(last.as_str(), |d| d.management_ip = Some("192.168.77.5".into()));
            assert!(!example_addresses(&doc).0.is_empty(), "{}", t.key);
            take_out_examples(&mut doc);
            let left: Vec<&str> = doc.devices.iter().filter_map(|d| d.management_ip.as_deref()).collect();
            assert_eq!(left, ["192.168.77.5"], "{}", t.key);
            assert!(doc.subnets.is_empty(), "{}", t.key);
        });
        assert_eq!(example_addresses(&Document::new("Empty")), Default::default());
    }

    #[test]
    fn addresses_match_the_vlan_a_device_is_plugged_into() {
        each(|t, doc| {
            let vlans: CidrIndex<Option<i64>> =
                doc.subnets.iter().map(|s| (Cidr::parse(&s.cidr).unwrap(), s.vlan_id)).collect();
            for d in doc.devices.iter().filter(|d| d.device_type != DeviceType::Switch) {
                let Some(ip) = d.management_ip.as_deref().and_then(parse_host) else { continue };
                let own = vlans.best(ip).unwrap().1;
                let mut carried =
                    doc.links.iter().filter(|l| l.touches(&d.id)).filter_map(|l| l.vlan.as_ref());
                if let Some(vlan) = own {
                    let vlan = vlan.to_string();
                    assert!(carried.any(|c| c.split(',').any(|v| v == vlan)), "{}: {}", t.key, d.name);
                }
            }
        });
    }

    #[test]
    fn devices_have_room_and_stand_inside_their_zones() {
        each(|t, doc| {
            let devices: Vec<&Device> = doc.devices.iter().collect();
            for (i, a) in devices.iter().enumerate() {
                for b in &devices[i + 1..] {
                    let clear = (a.x - b.x).abs() >= 144. || (a.y - b.y).abs() >= 144.;
                    assert!(clear, "{}: {} and {}", t.key, a.name, b.name);
                }
                for zone in doc.objects.iter().map(CanvasObject::bounds) {
                    let corner = Point { x: a.x + a.width, y: a.y + a.height };
                    let whole = zone.contains(Point { x: a.x, y: a.y }) && zone.contains(corner);
                    assert!(whole || !zone.intersects(&a.bounds()), "{}: {}", t.key, a.name);
                }
            }
        });
    }

    #[test]
    fn no_link_runs_behind_a_device_it_does_not_join() {
        each(|t, doc| {
            for l in doc.links.iter() {
                let [a, b] = [&l.source_id, &l.target_id]
                    .map(|id| doc.devices.get(id.as_str()).unwrap().bounds().center());
                for d in doc.devices.iter().filter(|d| !l.touches(&d.id)) {
                    let hit = (1..100).map(f64::from).any(|i| {
                        let (x, y) = (a.x + (b.x - a.x) * i / 100., a.y + (b.y - a.y) * i / 100.);
                        d.bounds().contains(Point { x, y })
                    });
                    assert!(!hit, "{}: {} is in the way of {:?}", t.key, d.name, (a, b));
                }
            }
        });
    }

    #[test]
    fn every_device_can_reach_every_other_as_drawn() {
        each(|t, doc| {
            for a in doc.devices.iter() {
                for b in doc.devices.iter() {
                    let r = trace(doc, &a.id, &b.id);
                    let stopped = matches!(r.verdict, Verdict::Blocked | Verdict::NoPath);
                    assert!(!stopped, "{}: {}", t.key, r.headline);
                    let vlan = r.checks.iter().find(|c| c.code == "vlan-change");
                    assert_eq!(vlan, None, "{}: {} to {}", t.key, a.name, b.name);
                }
            }
        });
    }

    #[test]
    fn the_redundant_ones_survive_losing_any_shared_device() {
        for (key, shared) in [
            ("redundant-office", "FW-1 FW-2 CORE-1 CORE-2"),
            ("leaf-spine", "Spine-1 Spine-2 Leaf-1 Leaf-2 Leaf-3 Leaf-4"),
            ("three-tier-app", "FW-1 FW-2 SW-1 SW-2"),
        ] {
            let doc = build(key).unwrap();
            let shared = ids(shared);
            for twin in plan_hardening(&doc) {
                let name = &doc.devices.get(twin.device.as_str()).unwrap().name;
                assert!(!shared.contains(name.as_str()), "{key}: {name}");
            }
        }
    }

    /// What a network engineer would say of each: no backup anywhere is not sound, one way
    /// out of a doubled network is fair, and all doubled but the desks is sound.
    #[test]
    fn every_template_has_the_score_it_deserves() {
        let scores: Vec<(&str, u8)> = TEMPLATES
            .iter()
            .map(|t| (t.key, nexmap_engine::analyze_health(&build(t.key).unwrap()).score))
            .collect();
        let deserved = [
            ("home", 66),
            ("shop", 75),
            ("home-lab", 40),
            ("small-office", 47),
            ("redundant-office", 90),
            ("campus", 67),
            ("hub-and-spoke", 70),
            ("hotel-wifi", 43),
            ("cctv", 52),
            ("dmz", 33),
            ("leaf-spine", 75),
            ("three-tier-app", 100),
            ("hybrid-cloud", 67),
        ];
        assert_eq!(scores, deserved);
    }

    #[test]
    fn keys_are_unique_and_templates_survive_being_written_as_text() {
        let keys: HashSet<&str> = TEMPLATES.iter().map(|t| t.key).collect();
        assert_eq!(keys.len(), TEMPLATES.len());
        assert!(build("nothing").is_none());
        each(|t, doc| {
            let parsed = nextext::parse(&nextext::serialise(doc));
            assert_eq!(parsed.problems, [], "{}", t.key);
            assert!(nextext::plan(doc, &parsed).is_empty(), "{}", t.key);
        });
    }

    #[test]
    fn inserting_twice_clashes_with_nothing() {
        for t in TEMPLATES {
            let mut doc = Document::new("Mine");
            insert(&mut doc, t.key, Point { x: 1000., y: 1000. }).unwrap();
            let added = insert(&mut doc, t.key, Point { x: 5000., y: 1000. }).unwrap();
            assert_eq!(validate(&doc), [], "{}", t.key);
            let of_added = |d: &&Device| added.contains(&d.id);
            let bounds = doc.devices.iter().filter(of_added).map(Device::bounds).reduce(|a, b| a.union(&b));
            assert!((bounds.unwrap().center().x - 5000.).abs() < 100.);
            assert!(doc.devices.iter().all(|d| d.management_ip.is_none()));
        }
    }
}
