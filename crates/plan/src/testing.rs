//! Builders shared by this crate's tests.

use std::collections::HashSet;

use nexmap_model::*;

/// A small deterministic generator, so a failing random case can be repeated.
pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn chance(&mut self, p: f64) -> bool {
        self.unit() < p
    }

    pub fn pick<'a, T>(&mut self, from: &'a [T]) -> &'a T {
        &from[self.below(from.len())]
    }
}

pub fn layer(doc: &Document) -> Id {
    doc.layers.at(0).unwrap().id.clone()
}

/// Adds a device whose id is its name.
pub fn add(doc: &mut Document, device_type: DeviceType, name: &str) -> Id {
    add_with(doc, device_type, name, |_| {})
}

pub fn add_with(
    doc: &mut Document,
    device_type: DeviceType,
    name: &str,
    edit: impl FnOnce(&mut Device),
) -> Id {
    let mut device = Device::new(device_type, 0., 0., layer(doc));
    device.id = name.into();
    device.name = name.into();
    edit(&mut device);
    let id = device.id.clone();
    doc.devices.insert(device);
    id
}

/// Links two devices by id; the link's id is "a-b".
pub fn join(doc: &mut Document, a: &str, b: &str) -> Id {
    join_with(doc, a, b, |_| {})
}

pub fn join_with(doc: &mut Document, a: &str, b: &str, edit: impl FnOnce(&mut Link)) -> Id {
    let mut link = Link::new(a.into(), b.into(), layer(doc));
    link.id = format!("{a}-{b}").into();
    edit(&mut link);
    let id = link.id.clone();
    doc.links.insert(link);
    id
}

pub fn port(name: &str, edit: impl FnOnce(&mut Interface)) -> Interface {
    let mut port = Interface { id: name.into(), name: name.into(), ..Interface::default() };
    edit(&mut port);
    port
}

/// A design from "type:name" words and "a-b" links.
pub fn design(devices: &str, links: &str) -> Document {
    let mut doc = Document::new("Test");
    for word in devices.split_whitespace() {
        let (device_type, name) = word.split_once(':').unwrap();
        add(&mut doc, device_type.into(), name);
    }
    for word in links.split_whitespace() {
        let (a, b) = word.split_once('-').unwrap();
        join(&mut doc, a, b);
    }
    doc
}

pub fn ids(names: &str) -> HashSet<Id> {
    names.split_whitespace().map(Id::from).collect()
}

/// 5,000 devices and 10,000 links: a tree, for depth, with random cross-links.
pub fn large() -> Document {
    let mut random = Random(42);
    let types = [DeviceType::Switch, DeviceType::Switch, DeviceType::Server, DeviceType::EndUser];
    let mut doc = Document::new("Large");
    let layer = layer(&doc);
    let mut ids = Vec::new();
    for i in 0..5000 {
        let device_type = if i == 0 { DeviceType::Isp } else { types[i % 4].clone() };
        let (x, y) = ((i % 100) as f64 * 160., (i / 100) as f64 * 150.);
        let mut device = Device::new(device_type, x, y, layer.clone());
        device.name = format!("D{i}");
        device.management_ip = Some(format!("10.{}.{}.{}", i / 1000, i % 1000 / 4, i % 4 + 10));
        ids.push(device.id.clone());
        doc.devices.insert(device);
    }
    for i in 1..10_001 {
        let a = if i < 5000 { i } else { random.below(5000) };
        let b = if i < 5000 { random.below(i) } else { (a + 1 + random.below(4998)) % 5000 };
        doc.links.insert(Link::new(ids[a].clone(), ids[b].clone(), layer.clone()));
    }
    doc
}
