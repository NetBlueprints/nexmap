//! Small builders the tests share.

use nexmap_model::*;

pub fn port(id: &str) -> Interface {
    Interface { id: id.into(), ..Interface::new(id) }
}

pub fn device(id: &str, device_type: DeviceType) -> Device {
    Device { id: id.into(), name: id.into(), ..Device::new(device_type, 0., 0., "l".into()) }
}

/// In rack `r1`.
pub fn racked(id: &str, device_type: DeviceType, ru: i32, span: i32) -> Device {
    Device { rack_id: Some("r1".into()), ru: Some(ru), ru_span: Some(span), ..device(id, device_type) }
}

/// Ports are named `{id}-0`, `{id}-1` and so on.
pub fn with_ports(mut device: Device, count: usize) -> Device {
    device.interfaces = (0..count).map(|i| port(&format!("{}-{i}", device.id))).collect();
    device
}

pub fn rack(id: &str, height: i32) -> Rack {
    Rack { id: id.into(), ru_height: height, ..Rack::new(id, 1) }
}

pub fn at(device: &str, port: &str) -> PortRef {
    PortRef { device_id: device.into(), iface_id: port.into() }
}

pub fn cable(id: &str, a: (&str, &str), b: (&str, &str)) -> RackCable {
    RackCable { id: id.into(), length_ft: Some(5.), ..RackCable::new(at(a.0, a.1), at(b.0, b.1), "#000") }
}

pub fn link(id: &str, a: &str, b: &str) -> Link {
    Link { id: id.into(), ..Link::new(a.into(), b.into(), "l".into()) }
}

/// A strip as high as rack `r1`, with outlet 1 at the top.
pub fn strip(id: &str, feed: PowerFeed, outlets: usize, height: i32) -> Device {
    Device {
        mount: Some(Mount::Rail),
        side: Some(Face::Rear),
        bay: Some(if feed == PowerFeed::A { Bay::Right } else { Bay::Left }),
        power_feed: Some(feed),
        interfaces: (1..=outlets)
            .map(|i| Interface { name: format!("C13-{i}"), ..port(&format!("{id}-o{i}")) })
            .collect(),
        ..racked(id, DeviceType::Ups, 1, height)
    }
}

/// A panel whose fronts `{id}f1…` are wired to its rears `{id}r1…`.
pub fn panel(id: &str, pairs: usize) -> Device {
    let mut panel = device(id, DeviceType::PatchPanel);
    for i in 1..=pairs {
        let (front, rear) = (format!("{id}f{i}"), format!("{id}r{i}"));
        panel.interfaces.push(Interface { through_to: Some(rear.as_str().into()), ..port(&front) });
        panel.interfaces.push(Interface {
            side: Some(Face::Rear),
            through_to: Some(front.as_str().into()),
            ..port(&rear)
        });
    }
    panel
}

pub fn document(
    racks: impl IntoIterator<Item = Rack>,
    devices: impl IntoIterator<Item = Device>,
    cables: impl IntoIterator<Item = RackCable>,
) -> Document {
    let mut document = Document::new("test");
    document.racks.extend(racks);
    document.devices.extend(devices);
    document.rack_cables.extend(cables);
    document
}

/// A repeatable source of numbers for property tests.
pub struct Dice(pub u64);

impl Dice {
    pub fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % limit.max(1)
    }

    pub fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }
}
