//! Designs of every size, from a router with three devices to a data hall, and some that are
//! awkward on purpose. The Sheet is laid out for each of them and looked at. All of it is
//! invented.

use nexmap_model::*;

/// Builds a design by names.
struct Making {
    doc: Document,
    layer: Id,
}

const COLOURS: [&str; 6] = ["#c79a2b", "#3b82f6", "#e4702a", "#2f9e58", "#9a6cf0", "#1c9aa8"];

impl Making {
    fn new(name: &str, about: &str) -> Self {
        let mut doc = Document::new(name);
        doc.project.description = about.into();
        let layer = doc.layers.ids().next().cloned().unwrap_or_default();
        Self { doc, layer }
    }

    fn device(&mut self, kind: DeviceType, name: &str, address: &str) -> Id {
        let mut own = Device::new(kind, 0., 0., self.layer.clone());
        let n = self.doc.devices.len() as f64;
        (own.x, own.y) = ((n % 20.) * 180., (n / 20.).floor() * 160.);
        own.name = name.into();
        own.management_ip = Some(address.to_owned()).filter(|a| !a.is_empty());
        let id = own.id.clone();
        self.doc.devices.insert(own);
        id
    }

    fn with(&mut self, id: &Id, change: impl FnOnce(&mut Device)) {
        self.doc.devices.update(id.as_str(), change);
    }

    fn made(&mut self, id: &Id, vendor: &str, model: &str, role: &str, notes: &str) {
        let some = |t: &str| Some(t.to_owned()).filter(|t| !t.is_empty());
        self.with(id, |d| {
            (d.vendor, d.model, d.role, d.notes) = (some(vendor), some(model), some(role), some(notes));
        });
    }

    /// Ports by the names of the first and the last, such as `1` to `24`.
    fn ports(&mut self, id: &Id, name: &str, count: usize, kind: &str, speed: &str) {
        self.with(id, |d| {
            for n in 1..=count {
                let name = if count == 1 { name.to_owned() } else { format!("{name}{n}") };
                let port =
                    Interface { kind: Some(kind.into()), speed: Some(speed.into()), ..Interface::new(name) };
                d.interfaces.push(port);
            }
        });
    }

    fn port(&self, id: &Id, name: &str) -> Option<Id> {
        let device = self.doc.devices.get(id.as_str())?;
        device.interfaces.iter().find(|p| p.name == name).map(|p| p.id.clone())
    }

    /// A cable between two ports. A port without a name is one nobody has written down.
    fn cable(&mut self, (a, at): (&Id, &str), (b, to): (&Id, &str), speed: &str, vlans: &str) -> Id {
        let mut link = Link::new(a.clone(), b.clone(), self.layer.clone());
        (link.source_iface_id, link.target_iface_id) = (self.port(a, at), self.port(b, to));
        link.link_type = Some("Ethernet".into());
        link.bandwidth = Some(speed.to_owned()).filter(|s| !s.is_empty());
        link.vlan = Some(vlans.to_owned()).filter(|v| !v.is_empty());
        if vlans.contains(',') {
            link.mode = Some(LinkMode::Trunk);
        }
        let id = link.id.clone();
        self.doc.links.insert(link);
        id
    }

    fn change(&mut self, link: &Id, change: impl FnOnce(&mut Link)) {
        self.doc.links.update(link.as_str(), change);
    }

    fn air(&mut self, a: &Id, b: &Id, vlans: &str) {
        let id = self.cable((a, ""), (b, ""), "", vlans);
        self.change(&id, |l| l.link_type = Some("Wi-Fi".into()));
    }

    fn net(&mut self, vlan: i64, name: &str, range: &str, note: &str) {
        let mut own = Vlan::new(vlan, name);
        own.color = COLOURS.get(self.doc.vlans.len()).map(|c| (*c).to_owned());
        own.notes = Some(note.to_owned()).filter(|n| !n.is_empty());
        self.doc.vlans.insert(own);
        if !range.is_empty() {
            self.doc.subnets.insert(Subnet {
                vlan_id: Some(vlan),
                name: Some(name.into()),
                ..Subnet::new(range)
            });
        }
    }

    fn place(&mut self, name: &str, kind: LocationKind, within: Option<&Id>) -> Id {
        let place = Location { parent_id: within.cloned(), ..Location::new(name, kind) };
        let id = place.id.clone();
        self.doc.locations.insert(place);
        id
    }

    fn stand(&mut self, all: &[&Id], place: &Id) {
        for id in all {
            self.with(id, |d| d.location_id = Some(place.clone()));
        }
    }

    fn service(&mut self, name: &str, kind: &str, on: &Target, needs: &[&Target]) -> Target {
        let made = Service {
            kind: Some(kind.to_owned()).filter(|k| !k.is_empty()),
            runs_on: vec![on.clone()],
            needs: needs.iter().map(|t| Need::new([(*t).clone()])).collect(),
            ..Service::new(name)
        };
        let id = made.id.clone();
        self.doc.services.insert(made);
        Target::service(id)
    }

    fn says(&mut self, service: &Target, address: &str, notes: &str) {
        let Some(id) = service.service_id() else { return };
        self.doc.services.update(id.as_str(), |s| {
            s.address = Some(address.to_owned()).filter(|t| !t.is_empty());
            s.notes = Some(notes.to_owned()).filter(|t| !t.is_empty());
        });
    }

    /// What it is called in the network, and what it runs.
    fn known(&mut self, id: &Id, hostname: &str, system: &str) {
        let some = |t: &str| Some(t.to_owned()).filter(|t| !t.is_empty());
        self.with(id, |d| (d.hostname, d.system) = (some(hostname), some(system)));
    }

    fn inside(&mut self, id: &Id, all: &[(HardwareKind, u32, &str, &str)]) {
        self.with(id, |d| {
            d.hardware.extend(all.iter().map(|(kind, count, name, size)| Hardware {
                count: Some(*count).filter(|n| *n > 1),
                size: Some((*size).to_owned()).filter(|s| !s.is_empty()),
                ..Hardware::new(kind.clone(), *name)
            }));
        });
    }

    fn pool(&mut self, id: &Id, name: &str, layout: &str, size: &str) -> Id {
        let pool = Pool { layout: Some(layout.into()), size: Some(size.into()), ..Pool::new(name) };
        let made = pool.id.clone();
        self.with(id, |d| d.pools.push(pool));
        made
    }

    fn wifi(&mut self, id: &Id, all: &[(&str, i64)]) {
        self.with(id, |d| d.wifi.extend(all.iter().map(|(name, vlan)| Wifi::new(*name, Some(*vlan)))));
    }

    /// What a network may reach: other VLANs, some of them only in part, and the internet.
    fn may(&mut self, vlan: i64, all: &[(i64, &str)], internet: bool) {
        let of = |n: i64| self.doc.vlans.iter().find(|v| v.vlan_id == n).map(|v| v.id.clone());
        let mut out: Vec<MayReach> = Vec::new();
        for (to, only) in all {
            let only = Some((*only).to_owned()).filter(|o| !o.is_empty());
            out.push(MayReach { only, ..MayReach::new(ReachKind::Vlan, of(*to)) });
        }
        out.extend(internet.then(|| MayReach::new(ReachKind::Internet, None)));
        if let Some(id) = of(vlan) {
            self.doc.vlans.update(id.as_str(), |v| v.may_reach = Some(out));
        }
    }

    fn serve(&mut self, service: &Target, change: impl FnOnce(&mut Service)) {
        if let Some(id) = service.service_id() {
            self.doc.services.update(id.as_str(), change);
        }
    }

    fn plug(&mut self, device: &Id, into: &Id, outlet: &str) {
        let outlet_id = self.port(into, outlet);
        self.doc.plugs.insert(Plug { outlet_id, ..Plug::new(device.clone(), Some(into.clone())) });
    }
}

fn on(id: &Id) -> Target {
    Target::device(id.clone())
}

/// One size: what it is called, and how it is made.
pub type Size = (&'static str, fn() -> Document);

/// All of them, the smallest first.
pub const ALL: [Size; 11] = [
    ("1-three-devices", three_devices),
    ("2-home", home),
    ("3-small-office", small_office),
    ("4-lab", lab),
    ("5-larger-lab", larger_lab),
    ("6-office", office),
    ("7-three-sites", three_sites),
    ("8-data-hall", data_hall),
    ("9a-awkward", awkward),
    ("9b-one-network", one_network),
    ("9c-forty-networks", forty_networks),
];

use DeviceType::{
    AccessPoint, Camera, DoorController, EndUser, Firewall, GameConsole, IotGateway, IpPhone, Isp, KvmSwitch,
    Laptop, Mobile, Nas, Ont, PointOfSale, Printer, Router, Server, Switch, Tv, Ups,
};

/// A router and three devices. No ports, no VLANs, no services.
pub fn three_devices() -> Document {
    let mut m = Making::new("Flat 4", "");
    let line = m.device(Isp, "Internet", "");
    let router = m.device(Router, "Router", "192.168.1.1");
    m.cable((&line, ""), (&router, ""), "", "");
    let computer = m.device(EndUser, "Desk", "192.168.1.20");
    m.cable((&router, ""), (&computer, ""), "", "");
    for (kind, name) in [(Laptop, "Laptop"), (Printer, "Printer")] {
        let own = m.device(kind, name, "");
        m.air(&router, &own, "");
    }
    m.doc
}

/// A home: a router with Wi-Fi, a small switch, a NAS with a few services.
pub fn home() -> Document {
    let mut m = Making::new("Fern Cottage", "Home of four");
    let line = m.device(Isp, "Internet", "");
    m.made(&line, "", "", "", "Fibre, 500 Mbit/s");
    let ont = m.device(Ont, "Fibre box", "");
    m.ports(&ont, "LAN", 1, "RJ45", "1G");
    let router = m.device(Router, "Router", "192.168.8.1");
    m.made(&router, "", "", "Wi-Fi router", "In the hall cupboard");
    m.with(&router, |d| d.wifi.push(Wifi::new("Fern", None)));
    m.ports(&router, "WAN", 1, "RJ45", "1G");
    m.ports(&router, "", 4, "RJ45", "1G");
    m.cable((&line, ""), (&ont, ""), "", "");
    m.cable((&ont, "LAN"), (&router, "WAN"), "1G", "");
    let nas = m.device(Nas, "NAS", "192.168.8.10");
    m.ports(&nas, "LAN", 1, "RJ45", "1G");
    m.cable((&router, "1"), (&nas, "LAN"), "1G", "");
    let switch = m.device(Switch, "Lounge switch", "");
    m.ports(&switch, "", 5, "RJ45", "1G");
    m.cable((&router, "2"), (&switch, "1"), "1G", "");
    for (port, kind, name) in [("2", Tv, "Television"), ("3", GameConsole, "Console")] {
        let own = m.device(kind, name, "");
        m.cable((&switch, port), (&own, ""), "1G", "");
    }
    let printer = m.device(Printer, "Printer", "192.168.8.30");
    m.cable((&router, "3"), (&printer, ""), "100M", "");
    for (kind, name) in [(Laptop, "Ada's laptop"), (Mobile, "Ada's phone"), (Mobile, "Ben's phone")] {
        let own = m.device(kind, name, "");
        m.air(&router, &own, "");
    }
    let system = m.service("NAS system", "nas", &on(&nas), &[]);
    let files = m.service("Family files", "samba", &system, &[]);
    m.service("Films", "jellyfin", &system, &[&files]);
    m.service("Photos", "immich", &system, &[&files]);
    m.doc
}

/// An office of twenty with one switch, a server and a UPS.
pub fn small_office() -> Document {
    let mut m = Making::new("Mill Lane 3", "Office of twenty");
    m.net(10, "Management", "10.3.10.0/24", "Switch, Wi-Fi and server");
    m.net(20, "Office", "10.3.20.0/24", "Desks, laptops and printers");
    m.net(30, "Phones", "10.3.30.0/24", "");
    m.net(40, "Guests", "10.3.40.0/24", "Only to the internet");
    let line = m.device(Isp, "Internet", "");
    m.made(&line, "", "", "", "Fibre with a fixed address");
    let wall = m.device(Firewall, "FW-1", "10.3.10.1");
    m.ports(&wall, "wan", 1, "RJ45", "1G");
    m.ports(&wall, "lan", 4, "RJ45", "1G");
    m.cable((&line, ""), (&wall, "wan"), "1G", "");
    let switch = m.device(Switch, "SW-1", "10.3.10.2");
    m.made(&switch, "", "24 ports with power", "switch", "");
    m.ports(&switch, "", 24, "RJ45", "1G");
    m.ports(&switch, "SFP", 2, "SFP+", "10G");
    m.cable((&wall, "lan1"), (&switch, "24"), "1G", "10, 20, 30, 40");
    for n in 1..=12 {
        let own = m.device(EndUser, &format!("Desk {n}"), "");
        m.cable((&switch, &n.to_string()), (&own, ""), "1G", "20");
    }
    for n in 1..=2 {
        let own = m.device(AccessPoint, &format!("Wi-Fi {n}"), &format!("10.3.10.{}", 10 + n));
        m.cable((&switch, &(12 + n).to_string()), (&own, ""), "1G", "10, 20, 40");
        for k in 1..=4 {
            let laptop = m.device(Laptop, &format!("Laptop {}", (n - 1) * 4 + k), "");
            m.air(&own, &laptop, "20");
        }
    }
    let printer = m.device(Printer, "Printer", "10.3.20.60");
    m.cable((&switch, "15"), (&printer, ""), "1G", "20");
    for n in 1..=3 {
        let own = m.device(IpPhone, &format!("Phone {n}"), "");
        m.cable((&switch, &(15 + n).to_string()), (&own, ""), "100M", "30");
    }
    let server = m.device(Server, "Server", "10.3.10.20");
    m.with(&server, |d| d.watts = Some(140.));
    m.ports(&server, "SFP", 1, "SFP+", "10G");
    m.cable((&switch, "SFP1"), (&server, "SFP1"), "10G", "10, 20, 30");
    m.cable((&switch, "SFP2"), (&server, ""), "10G", "10, 20, 30");
    let system = m.service("Proxmox VE", "proxmox-ve", &on(&server), &[]);
    let names = m.service("Accounts", "active-directory", &system, &[]);
    let files = m.service("Shared folders", "samba", &system, &[&names]);
    m.service("Bookkeeping", "", &system, &[&files]);
    m.service("Telephones", "freepbx", &system, &[]);
    m.service("Printing", "cups", &system, &[&names]);
    m.service("Backup", "veeam-backup", &system, &[&files]);
    let ups = m.device(Ups, "UPS", "");
    m.with(&ups, |d| d.battery_wh = Some(180.));
    for own in [&server, &switch, &wall] {
        m.plug(own, &ups, "");
    }
    let mut team = Person::new("Everybody", PersonKind::Team);
    team.size = Some(20);
    m.doc.people.insert(team);
    m.doc
}

/// A home lab with everything written down.
pub fn lab() -> Document {
    let mut m = Making::new("Attic lab", "Everything at home that runs all day");
    m.net(10, "MGMT", "10.40.10.0/24", "Switch, Wi-Fi and hosts");
    m.net(20, "HOME", "10.40.20.0/24", "Our own devices");
    m.net(30, "SERVERS", "10.40.30.0/24", "What we run for ourselves");
    m.net(40, "THINGS", "10.40.40.0/24", "Lamps and sensors");
    m.net(50, "GUESTS", "10.40.50.0/24", "Visitors");
    m.may(10, &[], true);
    m.may(20, &[(10, ""), (30, ""), (40, "")], true);
    m.may(30, &[(40, "Home Assistant")], true);
    m.may(40, &[], false);
    m.may(50, &[], true);
    let attic = m.place("Attic", LocationKind::Room, None);
    let line = m.device(Isp, "Internet", "");
    m.made(&line, "", "", "", "Fibre, address changes");
    let ont = m.device(Ont, "Fibre box", "");
    m.ports(&ont, "LAN", 1, "RJ45", "2.5G");
    let id = m.cable((&line, ""), (&ont, ""), "1G", "");
    m.change(&id, |l| (l.speed_down, l.speed_up) = (Some("1G".into()), Some("500M".into())));
    let wall = m.device(Firewall, "gate", "10.40.10.1");
    m.made(&wall, "", "", "router and firewall", "");
    m.known(&wall, "gate.lab.example", "OPNsense 26.7");
    use HardwareKind::{Disk, Graphics, Memory, Network, Processor};
    m.inside(&wall, &[(Processor, 1, "4 cores", ""), (Memory, 1, "", "16 GB"), (Disk, 1, "", "256 GB")]);
    for name in ["WAN", "LAN 1", "LAN 2", "OPT"] {
        m.ports(&wall, name, 1, "RJ45", "2.5G");
    }
    m.cable((&ont, "LAN"), (&wall, "WAN"), "1G", "");
    let switch = m.device(Switch, "attic-sw", "10.40.10.2");
    m.made(&switch, "", "8 ports with power, 2 cages", "switch", "");
    m.ports(&switch, "", 8, "RJ45", "2.5G");
    m.ports(&switch, "SFP+", 2, "SFP+", "10G");
    for n in 1..=2 {
        let id =
            m.cable((&wall, &format!("LAN {n}")), (&switch, &n.to_string()), "2.5G", "10, 20, 30, 40, 50");
        m.change(&id, |l| l.lacp = Some("LACP".into()));
    }
    let desk = m.device(EndUser, "study", "10.40.20.15");
    m.made(&desk, "", "", "workstation", "");
    m.known(&desk, "study.lab.example", "Fedora 43");
    m.inside(&desk, &[(Processor, 1, "8 cores", ""), (Memory, 1, "", "32 GB")]);
    m.cable((&switch, "3"), (&desk, ""), "2.5G", "20");
    let dock = m.device(Laptop, "work laptop", "");
    m.cable((&switch, "4"), (&dock, ""), "1G", "20");
    let radio = m.device(IotGateway, "radio", "10.40.40.10");
    m.made(&radio, "", "", "Zigbee coordinator", "");
    let id = m.cable((&switch, "5"), (&radio, ""), "100M", "40");
    m.change(&id, |l| l.link_type = Some("PoE".into()));
    let wifi = m.device(AccessPoint, "landing-ap", "10.40.10.3");
    let id = m.cable((&switch, "6"), (&wifi, ""), "2.5G", "10, 20, 40, 50");
    m.change(&id, |l| l.link_type = Some("PoE+".into()));
    m.wifi(&wifi, &[("Attic", 20), ("Attic things", 40), ("Attic guests", 50)]);
    let host = m.device(Server, "ridge", "10.40.10.20");
    m.made(&host, "", "Small server", "host", "");
    m.known(&host, "ridge.lab.example", "Proxmox VE 9");
    m.inside(
        &host,
        &[
            (Processor, 1, "14 cores, 20 threads", ""),
            (Memory, 2, "DDR5", "32 GB"),
            (Graphics, 1, "In the processor, for films", ""),
            (Network, 2, "SFP+", "10G"),
            (Disk, 2, "NVMe, mirrored", "2 TB"),
        ],
    );
    m.ports(&host, "SFP+", 1, "SFP+", "10G");
    m.cable((&switch, "SFP+1"), (&host, "SFP+"), "10G", "10, 20, 30, 40");
    let store = m.device(Nas, "cellar", "10.40.30.5");
    m.made(&store, "", "", "NAS", "");
    m.known(&store, "cellar.lab.example", "TrueNAS 25.10");
    m.inside(&store, &[(Processor, 1, "4 cores", ""), (Memory, 1, "ECC", "32 GB"), (Disk, 4, "", "12 TB")]);
    let pool = m.pool(&store, "Tank", "RAID-Z1", "33 TB");
    m.ports(&store, "SFP+", 1, "SFP+", "10G");
    m.cable((&switch, "SFP+2"), (&store, "SFP+"), "10G", "30");
    let ups = m.device(Ups, "ups", "");
    m.ports(&ups, "Outlet ", 2, "C13", "");
    m.stand(&[&host, &store, &ups], &attic);
    m.plug(&store, &ups, "Outlet 1");
    m.plug(&host, &ups, "Outlet 2");

    let gate = m.service("OPNsense", "opnsense", &on(&wall), &[]);
    m.service("Names", "unbound", &gate, &[]);
    m.service("Addresses", "kea-dhcp", &gate, &[]);
    let vpn = m.service("Way in from elsewhere", "wireguard", &gate, &[]);
    m.says(&vpn, "", "For our phones and laptops");

    let nas = m.service("System", "truenas", &on(&store), &[]);
    let films = m.service("films", "nfs-server", &nas, &[]);
    let pictures = m.service("pictures", "nfs-server", &nas, &[]);
    let papers = m.service("papers", "samba", &nas, &[]);
    for share in [&films, &pictures, &papers] {
        m.serve(share, |s| s.pool_id = Some(pool.clone()));
    }
    let away = m.service("Copies elsewhere", "backblaze-b2", &Target::internet(), &[]);
    let copies = m.service("Nightly copies", "restic", &nas, &[&away]);
    m.says(&copies, "", "Every night at two");

    let pve = m.service("Proxmox VE", "proxmox-ve", &on(&host), &[]);
    let hall = m.service("Home hub", "virtual-machine", &pve, &[]);
    m.says(&hall, "10.40.40.2", "");
    let bus = m.service("Messages", "mosquitto", &hall, &[]);
    let zigbee = m.service("Zigbee2MQTT", "zigbee2mqtt", &hall, &[&bus, &on(&radio)]);
    m.service("Home Assistant", "home-assistant", &hall, &[&zigbee]);
    let box_ = |m: &mut Making, n: u32| {
        let own = m.service(&format!("CT {n}"), "container", &pve, &[]);
        m.says(&own, &format!("10.40.30.{n}"), "");
        own
    };
    let edge = box_(&mut m, 200);
    let proxy = m.service("Caddy", "caddy", &edge, &[]);
    m.says(&proxy, "", "Every name comes in here");
    m.serve(&proxy, |s| {
        s.reach = Some(Reach::Open);
        s.ports.push(ServicePort::new(443, Protocol::Tcp));
    });
    let door = proxy.service_id().cloned();
    let reached = |m: &mut Making, service: &Target, open: bool| {
        m.serve(service, |s| {
            s.reach = Some(if open { Reach::Open } else { Reach::Inside });
            s.through_id = door.clone().filter(|_| open);
        });
    };
    let sign = m.service("Sign-in", "authelia", &edge, &[&proxy]);
    m.says(&sign, "in.lab.example", "");
    reached(&mut m, &sign, true);
    let base = box_(&mut m, 202);
    let figures = m.service("InfluxDB", "influxdb", &base, &[]);
    let charts = m.service("Grafana", "grafana", &base, &[&proxy, &figures]);
    m.says(&charts, "charts.lab.example", "");
    reached(&mut m, &charts, true);
    let all: [(&str, &str, &str, Option<&Target>); 13] = [
        ("Jellyfin", "jellyfin", "films", Some(&films)),
        ("Sonarr", "sonarr", "series", Some(&films)),
        ("Radarr", "radarr", "cinema", Some(&films)),
        ("Audiobookshelf", "audiobookshelf", "books", Some(&films)),
        ("Immich", "immich", "photos", Some(&pictures)),
        ("Nextcloud", "nextcloud", "cloud", None),
        ("Vaultwarden", "vaultwarden", "keys", None),
        ("Paperless-ngx", "paperless-ngx", "scans", Some(&papers)),
        ("Mealie", "mealie", "kitchen", None),
        ("Forgejo", "forgejo", "code", None),
        ("Uptime Kuma", "uptime-kuma", "status", None),
        ("FreshRSS", "freshrss", "news", None),
        ("Homepage", "homepage", "start", None),
    ];
    for (n, (name, kind, host, more)) in all.into_iter().enumerate() {
        let own = box_(&mut m, 210 + n as u32);
        let needs: Vec<&Target> = std::iter::once(&proxy).chain(more).collect();
        let made = m.service(name, kind, &own, &needs);
        m.says(&made, &format!("{host}.lab.example"), "");
        reached(&mut m, &made, !matches!(kind, "sonarr" | "radarr" | "paperless-ngx" | "mealie"));
    }
    let desk = m.service("CT 101", "container", &pve, &[]);
    m.says(&desk, "10.40.10.6", "");
    m.service("Wi-Fi control", "omada-controller", &desk, &[]);
    m.doc
}

/// Two hosts, two switches and eighty services.
pub fn larger_lab() -> Document {
    let mut m = Making::new("Quarry lab", "Two hosts that stand in for each other");
    let nets = [(10, "MGMT"), (20, "HOME"), (30, "APPS"), (35, "DATA"), (40, "THINGS"), (60, "STORAGE")];
    for (vlan, name) in nets {
        m.net(vlan, name, &format!("10.60.{vlan}.0/24"), "");
    }
    let cellar = m.place("Cellar", LocationKind::Room, None);
    let line = m.device(Isp, "Internet", "");
    let wall = m.device(Firewall, "gate-1", "10.60.10.1");
    m.ports(&wall, "", 6, "SFP+", "10G");
    m.cable((&line, ""), (&wall, "1"), "1G", "");
    let mut switches = Vec::new();
    for n in 1..=2 {
        let own = m.device(Switch, &format!("rack-sw-{n}"), &format!("10.60.10.{}", 1 + n));
        m.ports(&own, "", 24, "RJ45", "2.5G");
        m.ports(&own, "SFP+", 4, "SFP+", "10G");
        switches.push(own);
    }
    m.cable((&wall, "2"), (&switches[0], "SFP+1"), "10G", "10, 20, 30, 35, 40");
    m.cable((&switches[0], "SFP+2"), (&switches[1], "SFP+1"), "10G", "10, 20, 30, 35, 40, 60");
    let mut hosts = Vec::new();
    for n in 1..=2 {
        let own = m.device(Server, &format!("quarry-{n}"), &format!("10.60.10.{}", 10 + n));
        m.made(&own, "", "2U, 256 GB", "host", "Proxmox VE 9");
        m.ports(&own, "SFP+", 2, "SFP+", "10G");
        m.with(&own, |d| d.watts = Some(220.));
        m.cable((&switches[0], &format!("SFP+{}", 2 + n)), (&own, "SFP+1"), "10G", "10, 20, 30, 35, 40, 60");
        m.cable((&switches[1], &format!("SFP+{}", 2 + n)), (&own, "SFP+2"), "10G", "10, 20, 30, 35, 40, 60");
        hosts.push(own);
    }
    let store = m.device(Nas, "vault", "10.60.60.5");
    m.ports(&store, "", 2, "SFP+", "10G");
    m.cable((&switches[1], "SFP+2"), (&store, "1"), "10G", "60");
    let mut all = vec![
        wall.clone(),
        switches[0].clone(),
        switches[1].clone(),
        hosts[0].clone(),
        hosts[1].clone(),
        store.clone(),
    ];
    for (port, kind, name, vlan) in [
        ("1", EndUser, "bench", "20"),
        ("2", EndUser, "study", "20"),
        ("3", Printer, "printer", "20"),
        ("4", AccessPoint, "ap-hall", "10, 20, 40"),
        ("5", AccessPoint, "ap-loft", "10, 20, 40"),
        ("6", Camera, "cam-door", "40"),
        ("7", Camera, "cam-yard", "40"),
        ("8", IotGateway, "radio", "40"),
    ] {
        let own = m.device(kind, name, "");
        m.cable((&switches[0], port), (&own, ""), "1G", vlan);
    }
    for n in 1..=2 {
        let ups = m.device(Ups, &format!("ups-{n}"), "");
        m.with(&ups, |d| d.battery_wh = Some(900.));
        all.push(ups.clone());
        for own in
            if n == 1 { vec![&hosts[0], &switches[0], &wall] } else { vec![&hosts[1], &switches[1], &store] }
        {
            m.plug(own, &ups, "");
        }
    }
    m.stand(&all.iter().collect::<Vec<_>>(), &cellar);
    let nas = m.service("TrueNAS", "truenas", &on(&store), &[]);
    let shares: Vec<Target> =
        ["media", "photos", "documents", "vm-disks"].map(|n| m.service(n, "nfs-server", &nas, &[])).into();
    let kinds = [
        "jellyfin",
        "sonarr",
        "radarr",
        "lidarr",
        "prowlarr",
        "bazarr",
        "jellyseerr",
        "navidrome",
        "audiobookshelf",
        "kavita",
        "immich",
        "nextcloud",
        "vaultwarden",
        "paperless-ngx",
        "mealie",
        "gitea",
        "jenkins",
        "sonarqube",
        "grafana",
        "prometheus",
        "loki",
        "alertmanager",
        "uptime-kuma",
        "netdata",
        "home-assistant",
        "node-red",
        "mosquitto",
        "zigbee2mqtt",
        "frigate",
        "adguard-home",
        "unbound",
        "traefik",
        "authentik",
        "bookstack",
        "vikunja",
        "freshrss",
        "linkwarden",
        "it-tools",
        "ollama",
        "open-webui",
    ];
    for (h, host) in hosts.iter().enumerate() {
        let system = m.service("Proxmox VE", "proxmox-ve", &on(host), &[]);
        let base = m.service(&format!("db-{}", h + 1), "virtual-machine", &system, &[]);
        m.says(&base, &format!("10.60.35.{}", 10 + h), "");
        let database = m.service("PostgreSQL", "postgresql", &base, &[&shares[3]]);
        m.service("Redis", "redis", &base, &[]);
        for (n, kind) in kinds.iter().enumerate().filter(|(n, _)| n % 2 == h) {
            let own = m.service(&format!("ct-{}", 100 + n), "container", &system, &[]);
            let vlan = if (24..29).contains(&n) { 40 } else { 30 };
            m.says(&own, &format!("10.60.{vlan}.{}", 100 + n), "");
            let name = nexmap_services::find(kind).map_or(*kind, |k| k.name);
            let mut needs = vec![&database];
            needs.extend(shares.get(n / 6).filter(|_| n < 12));
            m.service(name, kind, &own, &needs);
            if n % 3 == 0 {
                m.service(&format!("{name} worker"), "script", &own, &[]);
            }
        }
        for n in 0..8 {
            let own = m.service(&format!("ct-{}", 180 + h * 8 + n), "container", &system, &[]);
            m.says(&own, &format!("10.60.30.{}", 180 + h * 8 + n), "");
            m.service(&format!("Test site {}", h * 8 + n + 1), "nginx", &own, &[]);
        }
    }
    m.doc
}

/// An office of three floors: two core switches, six on the floors, three hundred devices.
pub fn office() -> Document {
    let mut m = Making::new("Harbour House", "Three floors, 240 people");
    let nets = [
        "Management",
        "Office",
        "Phones",
        "Printers",
        "Cameras",
        "Doors",
        "Meeting rooms",
        "Servers",
        "Storage",
        "Visitors",
        "Workshop",
        "Building",
    ];
    for (n, name) in nets.iter().enumerate() {
        let vlan = 10 * (n as i64 + 1);
        m.net(vlan, name, &format!("10.80.{vlan}.0/24"), "");
    }
    let house = m.place("Harbour House", LocationKind::Building, None);
    let room = m.place("Server room", LocationKind::Room, Some(&house));
    let line = m.device(Isp, "Fibre", "");
    let second = m.device(Isp, "Second line", "");
    let mut walls = Vec::new();
    let mut cores = Vec::new();
    for n in 1..=2 {
        let wall = m.device(Firewall, &format!("FW-{n}"), &format!("10.80.10.{n}"));
        m.ports(&wall, "", 8, "SFP+", "10G");
        walls.push(wall);
        let core = m.device(Switch, &format!("CORE-{n}"), &format!("10.80.10.{}", 10 + n));
        m.ports(&core, "", 24, "SFP+", "10G");
        cores.push(core);
    }
    m.cable((&line, ""), (&walls[0], "1"), "1G", "");
    m.cable((&second, ""), (&walls[1], "1"), "1G", "");
    m.cable((&walls[0], "8"), (&walls[1], "8"), "10G", "");
    let every = "10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120";
    for (n, wall) in walls.iter().enumerate() {
        for (k, core) in cores.iter().enumerate() {
            m.cable((wall, &(2 + k).to_string()), (core, &(23 + n).to_string()), "10G", every);
        }
    }
    m.cable((&cores[0], "22"), (&cores[1], "22"), "10G", every);
    m.stand(&[&walls[0], &walls[1], &cores[0], &cores[1]], &room);
    let mut desk = 0;
    for n in 0..6 {
        let floor = n / 2 + 1;
        let place = if n % 2 == 0 {
            m.place(&format!("Floor {floor}"), LocationKind::Floor, Some(&house))
        } else {
            m.doc.locations.iter().last().map(|l| l.id.clone()).unwrap_or_default()
        };
        let access = m.device(Switch, &format!("ACC-{}", n + 1), &format!("10.80.10.{}", 21 + n));
        m.ports(&access, "", 48, "RJ45", "1G");
        m.ports(&access, "Up ", 2, "SFP+", "10G");
        m.stand(&[&access], &place);
        for (k, core) in cores.iter().enumerate() {
            m.cable((core, &(n + 1).to_string()), (&access, &format!("Up {}", k + 1)), "10G", every);
        }
        for p in 1..=46 {
            let (kind, name, vlan) = match p {
                1..=30 => {
                    desk += 1;
                    (EndUser, format!("Desk {desk}"), "20")
                }
                31..=36 => (IpPhone, format!("Phone {floor}{}{:02}", n % 2, p - 30), "30"),
                37..=38 => (Printer, format!("Printer {}-{}", n + 1, p - 36), "40"),
                39..=42 => (Camera, format!("Camera {}-{}", n + 1, p - 38), "50"),
                43..=44 => (AccessPoint, format!("AP {}-{}", n + 1, p - 42), "10, 20, 100"),
                45 => (DoorController, format!("Door {}", n + 1), "60"),
                _ => (Tv, format!("Screen {}", n + 1), "70"),
            };
            let own = m.device(kind, &name, "");
            m.cable((&access, &p.to_string()), (&own, ""), "1G", vlan);
            m.stand(&[&own], &place);
        }
    }
    let mut last: Option<Target> = None;
    for n in 0..4u32 {
        let own = m.device(Server, &format!("Host {}", n + 1), &format!("10.80.80.{}", 10 + n));
        m.ports(&own, "", 2, "SFP+", "10G");
        m.stand(&[&own], &room);
        for (k, core) in cores.iter().enumerate() {
            m.cable((core, &(10 + n).to_string()), (&own, &(k + 1).to_string()), "10G", "80, 90");
        }
        let system = m.service("VMware ESXi", "vmware-esxi", &on(&own), &[]);
        let kinds =
            ["active-directory", "samba", "postgresql", "exchange-server", "bookstack", "zammad", "grafana"];
        for (i, kind) in kinds.iter().enumerate().take(5 + n as usize % 3) {
            let vm = m.service(&format!("vm-{}{i}", n + 1), "virtual-machine", &system, &[]);
            m.says(&vm, &format!("10.80.80.{}", 20 + n as usize * 10 + i), "");
            let name = nexmap_services::find(kind).map_or(*kind, |k| k.name);
            let needs: Vec<&Target> = last.iter().collect();
            let made = m.service(&format!("{name} {}", n + 1), kind, &vm, &needs);
            if i == 0 && last.is_none() {
                last = Some(made);
            }
        }
        let ups = m.device(Ups, &format!("UPS {}", n + 1), "");
        m.stand(&[&ups], &room);
        m.plug(&own, &ups, "");
    }
    let mut team = Person::new("Everybody", PersonKind::Team);
    team.size = Some(240);
    m.doc.people.insert(team);
    m.doc
}

/// Three sites with links between them.
pub fn three_sites() -> Document {
    let mut m = Making::new("Tarn and Sons", "A yard and two shops");
    let cloud = m.device(Isp, "Internet", "");
    let mut gates = Vec::new();
    for (n, (site, shop)) in
        [("Yard", false), ("Shop, High Street", true), ("Shop, Station", true)].iter().enumerate()
    {
        let net = 100 + n as i64;
        m.net(net, site, &format!("10.{net}.0.0/24"), "");
        let place = m.place(site, LocationKind::Site, None);
        let gate = m.device(Firewall, &format!("gate-{}", n + 1), &format!("10.{net}.0.1"));
        m.cable((&cloud, ""), (&gate, ""), if *shop { "100M" } else { "1G" }, "");
        let switch = m.device(Switch, &format!("switch-{}", n + 1), &format!("10.{net}.0.2"));
        m.ports(&switch, "", 16, "RJ45", "1G");
        m.cable((&gate, ""), (&switch, "16"), "1G", &net.to_string());
        m.stand(&[&gate, &switch], &place);
        let things: Vec<(DeviceType, String)> = if *shop {
            vec![
                (PointOfSale, "Till 1".into()),
                (PointOfSale, "Till 2".into()),
                (Printer, "Receipts".into()),
                (Camera, "Camera".into()),
                (AccessPoint, "Wi-Fi".into()),
            ]
        } else {
            (1..=6).map(|k| (EndUser, format!("Desk {k}"))).chain([(Nas, "Files".into())]).collect()
        };
        for (k, (kind, name)) in things.into_iter().enumerate() {
            let own = m.device(kind.clone(), &name, &format!("10.{net}.0.{}", 20 + k));
            m.cable((&switch, &(k + 1).to_string()), (&own, ""), "1G", &net.to_string());
            m.stand(&[&own], &place);
            if kind == Nas {
                let system = m.service("System", "synology-dsm", &on(&own), &[]);
                let files = m.service("Orders and invoices", "samba", &system, &[]);
                m.service("Stock list", "odoo", &system, &[&files]);
                m.service("Copies", "restic", &system, &[]);
            }
        }
        gates.push(gate);
    }
    for n in 1..=2 {
        let id = m.cable((&gates[0], ""), (&gates[n], ""), "", "");
        m.change(&id, |l| (l.link_type, l.name) = (Some("VPN".into()), Some(format!("Tunnel {n}"))));
    }
    m.doc
}

/// Forty racks with two switches each, eight hundred devices and six hundred services.
pub fn data_hall() -> Document {
    let mut m = Making::new("Hall 2", "Forty racks on two feeds");
    for (vlan, name) in [(10, "Management"), (100, "Front"), (200, "Data"), (300, "Storage")] {
        m.net(vlan, name, &format!("10.{}.0.0/16", vlan / 10), "");
    }
    let line = m.device(Isp, "Carrier A", "");
    let other = m.device(Isp, "Carrier B", "");
    let mut spines = Vec::new();
    for n in 1..=2 {
        let own = m.device(Router, &format!("SPINE-{n}"), &format!("10.1.0.{n}"));
        m.with(&own, |d| d.look = Some("rack".into()));
        m.ports(&own, "", 48, "QSFP28", "100G");
        spines.push(own);
    }
    m.cable((&line, ""), (&spines[0], "48"), "100G", "");
    m.cable((&other, ""), (&spines[1], "48"), "100G", "");
    let hall = m.place("Hall 2", LocationKind::Building, None);
    let mut services = 0;
    for r in 0..40u32 {
        let row = char::from(b'A' + (r / 10) as u8);
        let place = m.place(&format!("Rack {row}{:02}", r % 10 + 1), LocationKind::Room, Some(&hall));
        let rack =
            Rack { location_id: Some(place.clone()), ..Rack::new(format!("{row}{:02}", r % 10 + 1), 42) };
        let rack_id = rack.id.clone();
        m.doc.racks.insert(rack);
        let mut tops = Vec::new();
        for (k, side) in ["a", "b"].iter().enumerate() {
            let own = m.device(
                Switch,
                &format!("{row}{:02}-{side}", r % 10 + 1),
                &format!("10.1.{}.{}", r + 1, k + 1),
            );
            m.ports(&own, "", 24, "SFP28", "25G");
            m.ports(&own, "Up ", 2, "QSFP28", "100G");
            m.cable((&spines[k], &(r + 1).to_string()), (&own, "Up 1"), "100G", "10, 100, 200, 300");
            m.with(&own, |d| {
                (d.rack_id, d.ru) = (Some(rack_id.clone()), Some(42 - k as i32));
                d.power_feed = Some(PowerFeed::Both);
            });
            tops.push(own);
        }
        for s in 1..=17u32 {
            let name = format!("{row}{:02}-s{s:02}", r % 10 + 1);
            let own = m.device(Server, &name, &format!("10.10.{}.{}", r + 1, s + 10));
            m.ports(&own, "", 2, "SFP28", "25G");
            for (k, top) in tops.iter().enumerate() {
                m.cable((top, &s.to_string()), (&own, &(k + 1).to_string()), "25G", "10, 100, 200, 300");
            }
            m.with(&own, |d| {
                (d.rack_id, d.ru) = (Some(rack_id.clone()), Some(2 * s as i32));
                d.power_feed = Some(PowerFeed::Both);
            });
            if services < 600 && s < 16 {
                services += 1;
                let kind = ["nginx", "postgresql", "redis", "haproxy", "elasticsearch"][s as usize % 5];
                m.service(&format!("{kind}-{services:03}"), kind, &on(&own), &[]);
            }
        }
        for (side, feed) in [("a", PowerFeed::A), ("b", PowerFeed::B)] {
            let strip = m.device(Ups, &format!("{row}{:02}-power-{side}", r % 10 + 1), "");
            m.ports(&strip, "Outlet ", 24, "C13", "");
            m.with(&strip, |d| {
                (d.look, d.rack_id, d.power_feed) = (Some("strip".into()), Some(rack_id.clone()), Some(feed));
            });
        }
    }
    m.doc
}

/// Two of everything, a ring, switches one behind the other, names without end, and things
/// that nobody joined to anything.
pub fn awkward() -> Document {
    let mut m = Making::new("The one that grew", "Nobody planned this");
    m.net(1, "Old", "192.168.0.0/22", "Everything, once");
    m.net(7, "New", "10.7.0.0/16", "");
    m.net(9, "", "", "");
    let lines = [m.device(Isp, "Line A", ""), m.device(Isp, "Line B", "")];
    let walls = [m.device(Firewall, "Wall A", "192.168.0.1"), m.device(Firewall, "Wall B", "192.168.0.2")];
    let ring: Vec<Id> = (1..=3).map(|n| m.device(Switch, &format!("Ring {n}"), "")).collect();
    for own in &ring {
        m.ports(own, "", 12, "RJ45", "1G");
    }
    for n in 0..2 {
        m.cable((&lines[n], ""), (&walls[n], ""), "1G", "");
        m.cable((&walls[n], ""), (&ring[0], &(n + 1).to_string()), "1G", "1, 7");
    }
    for (a, b) in [(0, 1), (1, 2), (2, 0)] {
        m.cable((&ring[a], "11"), (&ring[b], "12"), "1G", "1, 7, 9");
    }
    let mut at = ring[2].clone();
    for n in 1..=3 {
        let next = m.device(Switch, &format!("Behind {n}"), "");
        m.cable((&at, ""), (&next, ""), "", "");
        let own = m.device(EndUser, &format!("End {n}"), "");
        m.cable((&next, ""), (&own, ""), "", "");
        at = next;
    }
    let long = "The computer beside the window that only Margaret may restart";
    let own = m.device(EndUser, long, "192.168.1.77");
    m.cable((&ring[1], "3"), (&own, ""), "1G", "1");
    let both = m.device(Server, "Joined twice", "10.7.0.5");
    m.cable((&ring[0], "5"), (&both, ""), "1G", "7");
    m.cable((&ring[1], "5"), (&both, ""), "1G", "7");
    for n in 0..4 {
        m.service(&format!("Something that runs {n}"), "", &on(&both), &[]);
    }
    m.service("Nobody knows where", "postgresql", &Target::service(Id::from("gone")), &[]);
    let lonely = m.device(Printer, "Printer in the corridor", "");
    let _ = lonely;
    for n in 1..=5 {
        m.device(Camera, &format!("Camera {n}"), "");
    }
    let pair = [m.device(EndUser, "This one", ""), m.device(EndUser, "Joined to this one only", "")];
    m.cable((&pair[0], ""), (&pair[1], ""), "", "");
    let screen = m.device(KvmSwitch, "Screen and keys", "");
    let id = m.cable((&screen, ""), (&both, ""), "", "");
    m.change(&id, |l| l.link_type = Some("Console".into()));
    m.device(Ups, "UPS with nothing on it", "");
    m.doc
}

/// Two hundred machines in one network, with no word about ports.
pub fn one_network() -> Document {
    let mut m = Making::new("Everything flat", "");
    m.doc.subnets.insert(Subnet { name: Some("The network".into()), ..Subnet::new("172.16.0.0/16") });
    let router = m.device(Router, "Router", "172.16.0.1");
    for s in 0..8 {
        let switch = m.device(Switch, &format!("Switch {}", s + 1), &format!("172.16.0.{}", 10 + s));
        m.cable((&router, ""), (&switch, ""), "", "");
        for n in 0..25 {
            let kind = if n % 9 == 8 { Printer } else { EndUser };
            let own =
                m.device(kind, &format!("PC-{}{:02}", s + 1, n + 1), &format!("172.16.{}.{}", s + 1, n + 10));
            m.cable((&switch, ""), (&own, ""), "", "");
        }
    }
    m.doc
}

/// Forty networks on one switch.
pub fn forty_networks() -> Document {
    let mut m = Making::new("Every tenant a network", "");
    for n in 1..=40 {
        m.net(100 + n, &format!("Tenant {n}"), &format!("10.200.{n}.0/24"), "");
    }
    let line = m.device(Isp, "Internet", "");
    let router = m.device(Router, "Edge", "10.200.0.1");
    let switch = m.device(Switch, "Tenants", "10.200.0.2");
    m.ports(&switch, "", 48, "RJ45", "1G");
    m.cable((&line, ""), (&router, ""), "10G", "");
    let all: Vec<String> = (101..=140).map(|n: i32| n.to_string()).collect();
    m.cable((&router, ""), (&switch, "48"), "10G", &all.join(", "));
    for n in 1..=40 {
        let own = m.device(Router, &format!("Tenant router {n}"), &format!("10.200.{n}.1"));
        m.cable((&switch, &n.to_string()), (&own, ""), "1G", &(100 + n).to_string());
    }
    m.doc
}
