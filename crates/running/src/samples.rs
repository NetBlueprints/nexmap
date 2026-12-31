//! Two invented designs: a house and a small office.

use nexmap_engine::LengthUnit;
use nexmap_model::{
    Device, DeviceType, Document, Id, Interface, Link, Location, LocationKind, Need, Person, PersonKind,
    Plug, PortRef, Rack, Service, Target,
};
use nexmap_rack::{
    cabling::connect,
    catalogue::{gear, rack_kind},
    placement::mount_new,
};

pub(crate) struct Making {
    pub d: Document,
    pub layer: Id,
}

impl Making {
    pub fn new(name: &str) -> Self {
        let d = Document::new(name);
        let layer = d.layers.ids().next().cloned().unwrap_or_else(Id::new);
        Self { d, layer }
    }

    pub fn room(&mut self, name: &str) -> Id {
        let place = Location::new(name, LocationKind::Room);
        let id = place.id.clone();
        self.d.locations.insert(place);
        id
    }

    pub fn add(&mut self, kind: DeviceType, look: Option<&str>, name: &str, place: &Id, watts: f64) {
        let mut device = Device::new(kind, 0., 0., self.layer.clone());
        device.name = name.into();
        device.look = look.map(Into::into);
        device.location_id = Some(place.clone());
        device.watts = (watts > 0.).then_some(watts);
        self.d.devices.insert(device);
    }

    pub fn rack(&mut self, kind: &str, name: &str, place: &Id, units: &[(i32, &str, &str, f64)]) {
        let Some(kind) = rack_kind(kind) else { return };
        let rack = Rack {
            order: Some(self.d.racks.len() as f64),
            location_id: Some(place.clone()),
            ..kind.rack(name)
        };
        let id = rack.id.clone();
        self.d.racks.insert(rack);
        for (ru, key, name, watts) in units {
            let Some(gear) = gear(key) else { continue };
            let slot = gear.slot(*ru, gear.span_in(kind.height));
            if let Ok(made) = mount_new(&mut self.d, gear, id.as_str(), &slot) {
                self.d.devices.update(made.as_str(), |device| {
                    device.name = (*name).into();
                    if *watts > 0. {
                        device.watts = Some(*watts);
                    }
                });
            }
        }
    }

    pub fn id(&self, name: &str) -> Option<Id> {
        self.d.devices.iter().find(|d| d.name == name).map(|d| d.id.clone())
    }

    /// Patches two units of a rack, by the numbers of their ports.
    pub fn patch(&mut self, a: (&str, usize), b: (&str, usize), colour: &str) {
        let port = |me: &Self, (name, number): (&str, usize)| {
            let device = me.d.devices.iter().find(|d| d.name == name)?;
            Some(PortRef {
                device_id: device.id.clone(),
                iface_id: device.interfaces.get(number)?.id.clone(),
            })
        };
        if let (Some(a), Some(b)) = (port(self, a), port(self, b)) {
            let _ = connect(&mut self.d, a, b, colour, LengthUnit::default());
        }
    }

    /// Joins two devices on the diagram, from a port when the first has any.
    pub fn link(&mut self, a: (&str, Option<usize>), b: &str, kind: &str) {
        let (Some(from), Some(to)) = (self.id(a.0), self.id(b)) else { return };
        let mut link = Link::new(from.clone(), to, self.layer.clone());
        link.link_type = Some(kind.into());
        link.source_iface_id = a.1.and_then(|n| {
            self.d.devices.get(from.as_str())?.interfaces.get(n).map(|i: &Interface| i.id.clone())
        });
        self.d.links.insert(link);
    }

    pub fn plug(&mut self, what: &str, into: &str) {
        if let (Some(what), Some(into)) = (self.id(what), self.id(into)) {
            self.d.plugs.insert(Plug::new(what, Some(into)));
        }
    }

    /// A service, or else a device, by its name. An empty one is the internet.
    fn target(&self, name: &str) -> Option<Target> {
        if name.is_empty() {
            return Some(Target::internet());
        }
        let service = self.d.services.iter().find(|s| s.name == name).map(|s| Target::service(s.id.clone()));
        service.or_else(|| self.id(name).map(Target::device))
    }

    fn needs(&self, names: &[&str]) -> Vec<Need> {
        names.iter().filter_map(|n| self.target(n)).map(|t| Need::new([t])).collect()
    }

    fn service(&mut self, name: &str, kind: &str, on: &str, needs: &[&str]) {
        let made = Service {
            kind: Some(kind.into()),
            runs_on: self.target(on).into_iter().collect(),
            needs: self.needs(needs),
            ..Service::new(name)
        };
        self.d.services.insert(made);
    }

    fn person(&mut self, name: &str, at: &str, needs: &[&str]) {
        let made = Person {
            devices: self.id(at).into_iter().collect(),
            needs: self.needs(needs),
            ..Person::new(name, PersonKind::Person)
        };
        self.d.people.insert(made);
    }
}

/// A house with a study, a cupboard with a small rack, a garden and the street.
pub fn home() -> Document {
    use DeviceType as T;
    let mut m = Making::new("Linden Row 4");
    let living = m.room("Living room");
    let cupboard = m.room("Cupboard");
    let study = m.room("Study");
    let garden = m.room("Garden");
    let street = m.room("Street");
    m.add(T::Isp, Some("cabinet"), "Fibre line", &street, 0.);
    m.add(T::Ont, Some("wall"), "Fibre box", &cupboard, 8.);
    m.rack(
        "wall-9u",
        "Cupboard",
        &cupboard,
        &[
            (9, "patch-24", "patch-01", 0.),
            (8, "cable-mgr", "cm-01", 0.),
            (7, "sw-16", "Switch", 30.),
            (6, "vented", "vent-01", 0.),
            (5, "router", "Router", 24.),
            (4, "blank", "blank-01", 0.),
            (3, "nas-1u", "NAS", 42.),
            (2, "vented", "vent-02", 0.),
            (1, "pdu-1u", "PDU", 0.),
        ],
    );
    m.add(T::Ups, Some("tower"), "UPS", &cupboard, 0.);
    m.add(T::Ups, Some("strip"), "Power strip", &study, 0.);
    m.add(T::Server, Some("tower"), "Home server", &study, 65.);
    m.add(T::EndUser, None, "Study PC", &study, 90.);
    m.add(T::Tv, None, "TV", &living, 110.);
    m.add(T::AccessPoint, Some("wall"), "Wi-Fi", &living, 11.);
    m.add(T::Mobile, Some("tablet"), "Tablet", &living, 0.);
    m.add(T::Laptop, None, "Laptop", &garden, 30.);
    m.patch(("Router", 0), ("Switch", 15), "#eab308");
    m.patch(("NAS", 0), ("Switch", 14), "#059669");
    m.link(("Fibre line", None), "Fibre box", "Fibre");
    m.link(("Router", Some(7)), "Fibre box", "Ethernet");
    m.link(("Switch", Some(0)), "Home server", "Ethernet");
    m.link(("Switch", Some(2)), "Study PC", "Ethernet");
    m.link(("Switch", Some(4)), "TV", "Ethernet");
    m.link(("Switch", Some(6)), "Wi-Fi", "Ethernet");
    m.link(("Wi-Fi", None), "Laptop", "Wi-Fi");
    m.link(("Wi-Fi", None), "Tablet", "Wi-Fi");
    m.plug("PDU", "UPS");
    m.plug("Fibre box", "UPS");
    m.plug("Home server", "Power strip");
    m.plug("Study PC", "Power strip");
    if let Some(ups) = m.id("UPS") {
        m.d.devices.update(ups.as_str(), |d| d.battery_wh = Some(84.));
    }
    m.service("Films", "jellyfin", "Home server", &["NAS"]);
    m.service("Photos", "immich", "Home server", &["NAS"]);
    m.service("DNS", "dns-server", "Home server", &[]);
    m.service("Lights", "home-assistant", "Home server", &[]);
    m.service("Backups", "backup-server", "Home server", &["NAS"]);
    m.person("Sam", "TV", &["Films"]);
    m.person("Otto", "Tablet", &["Lights"]);
    m.person("Ada", "Study PC", &["Photos"]);
    m.person("Kit", "Laptop", &["", "DNS"]);
    m.d
}

/// A small office: a reception, desks, and a server room with one full rack.
pub fn office() -> Document {
    use DeviceType as T;
    let mut m = Making::new("Quay Street 9");
    let reception = m.room("Reception");
    let desks = m.room("Open office");
    let server = m.room("Server room");
    let street = m.room("Street");
    m.add(T::Isp, Some("cabinet"), "Fibre line", &street, 0.);
    m.rack(
        "std-24u-deep",
        "Rack 1",
        &server,
        &[
            (24, "patch-48", "patch-01", 0.),
            (23, "cable-mgr", "cm-01", 0.),
            (22, "sw-48", "Switch 1", 70.),
            (21, "sw-48", "Switch 2", 70.),
            (20, "cable-mgr", "cm-02", 0.),
            (19, "firewall", "Firewall", 40.),
            (18, "blank", "blank-01", 0.),
            (16, "server-2u", "Host 1", 210.),
            (14, "server-2u", "Host 2", 210.),
            (13, "vented", "vent-01", 0.),
            (11, "nas-2u", "File server", 120.),
            (10, "blank", "blank-02", 0.),
            (9, "server-1u", "Backup host", 90.),
            (8, "pdu-1u", "PDU", 0.),
            (7, "pdu-1u", "PDU 2", 0.),
            (4, "drawer", "drawer-01", 0.),
            (1, "ups-3u", "Rack UPS", 0.),
        ],
    );
    m.add(T::Ups, Some("strip"), "Floor strip", &desks, 0.);
    m.add(T::EndUser, None, "Desk 1", &desks, 85.);
    m.add(T::Laptop, None, "Laptop", &desks, 30.);
    m.add(T::Printer, Some("office"), "Printer", &desks, 160.);
    m.add(T::EndUser, Some("all-in-one"), "Front desk", &reception, 70.);
    m.add(T::DigitalSign, Some("wall"), "Welcome sign", &reception, 60.);
    m.add(T::AccessPoint, Some("wall"), "Wi-Fi", &desks, 11.);
    m.add(T::DoorController, Some("reader"), "Door reader", &reception, 6.);
    m.add(T::IpPhone, None, "Phone", &reception, 5.);
    m.patch(("Firewall", 1), ("Switch 1", 47), "#eab308");
    m.patch(("Switch 1", 46), ("Switch 2", 47), "#eab308");
    m.patch(("Host 1", 0), ("Switch 1", 0), "#059669");
    m.patch(("Host 1", 1), ("Switch 2", 0), "#059669");
    m.patch(("Host 2", 0), ("Switch 1", 1), "#059669");
    m.patch(("Host 2", 1), ("Switch 2", 1), "#059669");
    m.patch(("File server", 0), ("Switch 1", 2), "#7c3aed");
    m.patch(("Backup host", 0), ("Switch 2", 3), "#7c3aed");
    for i in 0..6 {
        m.patch(("patch-01", i), ("Switch 1", 12 + i), "#2563eb");
        m.patch(("patch-01", 24 + i), ("Switch 2", 24 + i), "#2563eb");
    }
    m.link(("Firewall", Some(0)), "Fibre line", "Fibre");
    m.link(("patch-01", Some(0)), "Desk 1", "Ethernet");
    m.link(("Wi-Fi", None), "Laptop", "Wi-Fi");
    m.link(("patch-01", Some(2)), "Printer", "Ethernet");
    m.link(("patch-01", Some(3)), "Front desk", "Ethernet");
    m.link(("patch-01", Some(4)), "Welcome sign", "Ethernet");
    m.link(("patch-01", Some(5)), "Door reader", "Ethernet");
    m.link(("Switch 2", Some(30)), "Wi-Fi", "Ethernet");
    m.link(("Switch 2", Some(31)), "Phone", "Ethernet");
    m.plug("Desk 1", "Floor strip");
    m.plug("Laptop", "Floor strip");
    m.service("Sign-in", "directory-server", "Host 1", &[]);
    m.service("DNS", "dns-server", "Host 1", &[]);
    m.service("Doors", "access-control", "Host 1", &[]);
    m.service("Invoices", "web-app", "Host 2", &["File server"]);
    m.service("Mail", "mail-server", "Host 2", &[]);
    m.service("Phones", "phone-system", "Host 2", &[]);
    m.person("Reception", "Front desk", &["Sign-in", "Phones"]);
    m.person("Accounts", "Desk 1", &["Invoices"]);
    m.person("Sales", "Laptop", &["", "DNS"]);
    m.d
}
