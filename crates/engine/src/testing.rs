//! A short way to write designs in tests.

use nexmap_model::*;

/// Adds to a document by id, so tests can name what they expect back.
pub struct Design(pub Document);

impl Design {
    pub fn new() -> Self {
        Self(Document::new("Test"))
    }

    /// Switches named after their ids.
    pub fn switches(ids: &[&str]) -> Self {
        ids.iter().fold(Self::new(), |design, id| design.device(DeviceType::Switch, id, |_| {}))
    }

    pub fn device(mut self, kind: DeviceType, id: &str, edit: impl FnOnce(&mut Device)) -> Self {
        let mut device = Device { id: id.into(), name: id.into(), ..Device::new(kind, 0., 0., "l".into()) };
        edit(&mut device);
        self.0.devices.insert(device);
        self
    }

    /// Links named `a-b`; a second one between the same two is `a-b-2`.
    pub fn link(self, a: &str, b: &str) -> Self {
        self.link_with(a, b, |_| {})
    }

    pub fn link_with(mut self, a: &str, b: &str, edit: impl FnOnce(&mut Link)) -> Self {
        let mut id = format!("{a}-{b}");
        if self.0.links.contains(&id) {
            id += "-2";
        }
        let mut link = Link { id: id.into(), ..Link::new(a.into(), b.into(), "l".into()) };
        edit(&mut link);
        self.0.links.insert(link);
        self
    }

    pub fn links(self, pairs: &[(&str, &str)]) -> Self {
        pairs.iter().fold(self, |design, (a, b)| design.link(a, b))
    }

    /// The subnet's id is its name.
    pub fn subnet(mut self, cidr: &str, name: &str, edit: impl FnOnce(&mut Subnet)) -> Self {
        let mut subnet = Subnet { id: name.into(), name: Some(name.into()), ..Subnet::new(cidr) };
        edit(&mut subnet);
        self.0.subnets.insert(subnet);
        self
    }

    pub fn cable(mut self, a: (&str, &str), b: (&str, &str)) -> Self {
        let end = |(device, port): (&str, &str)| PortRef { device_id: device.into(), iface_id: port.into() };
        self.0.rack_cables.insert(RackCable::new(end(a), end(b), "#22d3ee"));
        self
    }
}

/// A port whose name is also its id.
pub fn port(name: &str, vlan: Option<u16>) -> Interface {
    Interface { id: name.into(), vlan, ..Interface::new(name) }
}

pub fn role(name: &str) -> impl FnOnce(&mut Device) {
    let name = name.to_owned();
    |device| device.role = Some(name)
}

pub fn names(ids: &[Id]) -> Vec<&str> {
    ids.iter().map(Id::as_str).collect()
}
