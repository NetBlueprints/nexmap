#![allow(dead_code)]

use nexmap_import::{Edit, Preview, read, read_text};
use nexmap_model::{Device, DeviceType, Document, Id, Interface, Link, Vlan};

/// A recorded or hand-written sample from `tests/fixtures`.
macro_rules! fixture {
    ($name:literal) => {
        include_str!(concat!("../fixtures/", $name, ".txt"))
    };
}

pub const CDP_DETAIL_IOS: &str = fixture!("cdp_detail_ios");
pub const CDP_DETAIL_NXOS: &str = fixture!("cdp_detail_nxos");
pub const CDP_BRIEF_IOS: &str = fixture!("cdp_brief_ios");
pub const LLDP_DETAIL_IOS: &str = fixture!("lldp_detail_ios");
pub const LLDP_DETAIL_NXOS: &str = fixture!("lldp_nxos_detail");
pub const LLDPCTL: &str = fixture!("lldpctl");
pub const LLDP_ARISTA: &str = fixture!("lldp_arista");
pub const LLDP_BRIEF: &str = fixture!("lldp_brief");
pub const ARP_CISCO: &str = fixture!("arp_cisco");
pub const ARP_NXOS: &str = fixture!("arp_nxos");
pub const ARP_IP_NEIGH: &str = fixture!("arp_linux_ipneigh");
pub const ARP_LINUX: &str = fixture!("arp_linux_arpa");
pub const ARP_LINUX_N: &str = fixture!("arp_linux_n");
pub const ARP_WINDOWS: &str = fixture!("arp_windows");
pub const ARP_MACOS: &str = fixture!("arp_macos");
pub const TRIANGLE: &str = fixture!("triangle");
pub const IOS_STATUS: &str = fixture!("ios_status");
pub const IOS_VLAN: &str = fixture!("ios_vlan");
pub const IOS_IP: &str = fixture!("ios_ip");
pub const IOS_MAC: &str = fixture!("ios_mac");
pub const IOS_VERSION: &str = fixture!("ios_version");
pub const INVENTORY: &str = fixture!("inventory");
pub const CONFIG: &str = fixture!("config");
pub const NXOS_SESSION: &str = fixture!("nxos_session");
pub const ARISTA_SESSION: &str = fixture!("arista_session");

pub const SERVICES_SCHOOL: &str = fixture!("services_school");
pub const SERVICES_WIKI: &str = fixture!("services_wiki");
pub const SERVICES_MACHINES: &str = fixture!("services_machines");
pub const SERVICES_COMPANY: &str = fixture!("services_company");

pub const COMMAND_OUTPUT: &[&str] = &[
    CDP_DETAIL_IOS,
    CDP_DETAIL_NXOS,
    CDP_BRIEF_IOS,
    LLDP_DETAIL_IOS,
    LLDP_DETAIL_NXOS,
    LLDPCTL,
    LLDP_ARISTA,
    LLDP_BRIEF,
    ARP_CISCO,
    ARP_NXOS,
    ARP_IP_NEIGH,
    ARP_LINUX,
    ARP_LINUX_N,
    ARP_WINDOWS,
    ARP_MACOS,
    TRIANGLE,
    IOS_STATUS,
    IOS_VLAN,
    IOS_IP,
    IOS_MAC,
    IOS_VERSION,
    INVENTORY,
    CONFIG,
    NXOS_SESSION,
    ARISTA_SESSION,
];

pub fn empty() -> Document {
    Document::new("Test")
}

pub fn device(name: &str, kind: DeviceType) -> Device {
    Device { name: name.into(), ..Device::new(kind, 0., 0., Id::from("layer")) }
}

pub fn switch(name: &str, ports: &[&str]) -> Device {
    Device {
        interfaces: ports.iter().map(|p| Interface::new(*p)).collect(),
        ..device(name, DeviceType::Switch)
    }
}

pub fn design(devices: Vec<Device>, links: Vec<Link>, vlans: Vec<Vlan>) -> Document {
    let mut document = empty();
    document.devices.extend(devices);
    document.links.extend(links);
    document.vlans.extend(vlans);
    document
}

/// Imports into a document and returns it with the preview.
pub fn import(text: &str, document: &Document) -> (Document, Preview) {
    let preview = read_text(text, document).unwrap();
    (applied(&preview, document), preview)
}

pub fn import_file(bytes: &[u8], name: &str, document: &Document) -> (Document, Preview) {
    let preview = read(bytes, Some(name), document).unwrap();
    (applied(&preview, document), preview)
}

pub fn applied(preview: &Preview, document: &Document) -> Document {
    let mut after = document.clone();
    preview.apply(&mut after);
    after
}

pub fn named<'a>(document: &'a Document, name: &str) -> &'a Device {
    document.devices.iter().find(|d| d.name == name).unwrap_or_else(|| {
        panic!("no device called {name}; there are {:?}", names(document));
    })
}

/// Device names, sorted.
pub fn names(document: &Document) -> Vec<&str> {
    let mut names: Vec<&str> = document.devices.iter().map(|d| d.name.as_str()).collect();
    names.sort_unstable();
    names
}

/// `sw1:Gi1/0/1 - sw2:Gi1/0/2` for each link, whichever way round it was drawn.
pub fn links(document: &Document) -> Vec<String> {
    let mut all: Vec<String> = document
        .links
        .iter()
        .map(|link| {
            let end = |id: &Id, port: &Option<String>| {
                format!(
                    "{}:{}",
                    document.devices.get(id.as_str()).unwrap().name,
                    port.as_deref().unwrap_or("")
                )
            };
            let mut ends =
                [end(&link.source_id, &link.source_interface), end(&link.target_id, &link.target_interface)];
            ends.sort();
            ends.join(" - ")
        })
        .collect();
    all.sort();
    all
}

pub fn port_names(device: &Device) -> Vec<&str> {
    let mut names: Vec<&str> = device.interfaces.iter().map(|p| p.name.as_str()).collect();
    names.sort_unstable();
    names
}

pub fn port<'a>(device: &'a Device, name: &str) -> &'a Interface {
    device.interfaces.iter().find(|p| p.name == name).unwrap_or_else(|| {
        panic!("{} has no port {name}; it has {:?}", device.name, port_names(device));
    })
}

pub fn said(preview: &Preview, text: &str) -> bool {
    preview.left_out.iter().chain(&preview.notes).any(|note| note.contains(text))
}

/// Everything a document stores, to look for what must not be there.
pub fn stored(document: &Document, preview: &Preview) -> String {
    let edits: Vec<&Edit> = preview.changes.iter().flat_map(|c| &c.edits).collect();
    format!(
        "{document:?}{edits:?}{:?}{:?}{:?}{:?}",
        preview.changes, preview.left_out, preview.notes, preview.source
    )
}
