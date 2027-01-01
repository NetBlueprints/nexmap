//! One value of the design as something to read, check and type into. The
//! inspector and the tables both use these, so a field behaves the same everywhere.

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
};

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{self as keys_of, Input, InputEvent, InputState, Textarea, TextareaState},
        menu::{DropdownMenu as _, PopupMenuItem},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_engine::ip::{Cidr, is_valid_address, parse_ip};
use nexmap_model::{
    Device, Document, Id, Interface, Link, Need, ObjectContent, Person, PersonKind, Protocol, Service,
    ServicePort,
};

use nexmap_running::typed;

use super::{
    picker::{Choice, Picker, PickerEvent},
    session::{Event, Session},
};
use crate::{
    secrets,
    theme::{MONO, Signal},
    ui::{eyebrow, tab_leaves},
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    ProjectName,
    ProjectDescription,
    LayerName,
    ViewName,
    Name,
    Vendor,
    Model,
    Role,
    Address,
    Serial,
    AssetTag,
    Owner,
    Warranty,
    Place,
    Notes,
    /// What a device is called in the network, and what it runs.
    Hostname,
    System,
    /// What is inside it, a line for each, and what it keeps data on.
    Inside,
    Storage,
    WifiNames,
    RackUnit,
    PortName(Id),
    PortSpeed(Id),
    PortVlan(Id),
    PortAddress(Id),
    PortMedia(Id),
    PortNotes(Id),
    PortTagged(Id),
    LinkName,
    LinkType,
    Bandwidth,
    Vlans,
    NativeVlan,
    Lacp,
    Circuit,
    SpeedDown,
    SpeedUp,
    ZoneLabel,
    SubnetRange,
    SubnetName,
    SubnetGateway,
    SubnetVlan,
    SubnetNotes,
    SubnetReach,
    VlanNumber,
    VlanName,
    VlanNotes,
    /// What a network may reach.
    VlanReach,
    /// Of a place in the tree. [`Self::Place`] is where a device says it is, in words.
    PlaceName,
    PlaceCode,
    PlaceNotes,
    RackName,
    RackSite,
    RackNotes,
    /// What a battery holds, of a UPS.
    Battery,
    /// What a device draws.
    Watts,
    ServiceName,
    ServiceAddress,
    ServicePublicName,
    ServiceSize,
    ServiceNetwork,
    ServicePort(Id),
    ServicePortName(Id),
    ServiceVersion,
    ServiceImage,
    ServiceProject,
    ServiceContainer,
    ServiceData,
    ServiceBackup,
    ServiceStart,
    ServicePriority,
    ServiceNotes,
    /// What a need is for, in one's own words. Of a service or of people.
    NeedNotes(Id),
    PersonName,
    PersonSize,
    PersonRole,
    PersonContact,
    PersonNotes,
}

/// "8080", "8000-8010/udp", or "8080:80" where a container has another port inside.
pub fn port_words(port: &ServicePort) -> String {
    let Some(first) = port.port else { return String::new() };
    let mut out = first.to_string();
    if let Some(last) = port.to {
        out += &format!("-{last}");
    }
    if let Some(inside) = port.inside {
        out += &format!(":{inside}");
    }
    match &port.protocol {
        None | Some(Protocol::Tcp) => out,
        Some(other) => format!("{out}/{other}"),
    }
}

type PortRead = (u16, Option<u16>, Option<u16>, Option<Protocol>);

/// Reads what [`port_words`] writes.
fn read_port(text: &str) -> Option<PortRead> {
    let text = text.trim().to_ascii_lowercase();
    let (numbers, protocol) = match text.split_once('/') {
        Some((numbers, protocol)) => (numbers, Some(Protocol::from(protocol.trim()))),
        None => (text.as_str(), None),
    };
    if protocol.as_ref().is_some_and(|p| !Protocol::ALL.contains(p)) {
        return None;
    }
    let number = |t: &str| t.trim().parse::<u16>().ok().filter(|n| *n > 0);
    let (numbers, inside) = match numbers.split_once(':') {
        Some((numbers, inside)) => (numbers, Some(number(inside)?)),
        None => (numbers, None),
    };
    let (first, last) = match numbers.split_once('-') {
        Some((first, last)) => (number(first)?, Some(number(last)?)),
        None => (number(numbers)?, None),
    };
    let sound = last.is_none_or(|last| last > first);
    sound.then_some((first, last, inside, protocol.filter(|p| *p != Protocol::Tcp)))
}

/// "20, 30-32"
fn read_tags(text: &str) -> Option<Vec<u16>> {
    if text.trim().is_empty() {
        return Some(Vec::new());
    }
    let all = nexmap_plan::colour::parse_vlan_list(text, &Default::default());
    let sound = text.chars().all(|c| c.is_ascii_digit() || matches!(c, ' ' | ',' | '-'));
    (sound && !all.is_empty()).then(|| all.into_iter().collect())
}

fn filled(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

impl Field {
    pub fn label(&self) -> &'static str {
        match self {
            Self::ProjectName | Self::Name | Self::LayerName | Self::ViewName | Self::PortName(_) => "Name",
            Self::LinkName | Self::ZoneLabel => "Label",
            Self::ProjectDescription => "Description",
            Self::Vendor => "Vendor",
            Self::Model => "Model",
            Self::Role => "Role",
            Self::Address => "Management address",
            Self::Serial => "Serial number",
            Self::AssetTag => "Asset tag",
            Self::Owner => "Owner",
            Self::Warranty => "Warranty ends",
            Self::Place | Self::RackSite => "Location in words",
            Self::PlaceName | Self::RackName => "Name",
            Self::PlaceCode => "Short code",
            Self::Notes
            | Self::SubnetNotes
            | Self::VlanNotes
            | Self::PortNotes(_)
            | Self::PlaceNotes
            | Self::RackNotes => "Notes",
            Self::PortMedia(_) => "Media",
            Self::RackUnit => "Lowest unit",
            Self::PortSpeed(_) | Self::Bandwidth => "Speed",
            Self::PortVlan(_) | Self::SubnetVlan => "VLAN",
            Self::PortAddress(_) => "Address",
            Self::LinkType => "Type",
            Self::Vlans => "VLANs",
            Self::NativeVlan => "Native VLAN",
            Self::Lacp => "Port channel",
            Self::Circuit => "Circuit",
            Self::SpeedDown => "Speed down",
            Self::SpeedUp => "Speed up",
            Self::Hostname => "Name in the network",
            Self::System => "System",
            Self::Inside => "Inside it",
            Self::Storage => "Storage",
            Self::WifiNames => "Wi-Fi networks",
            Self::PortTagged(_) => "Tagged VLANs",
            Self::VlanReach | Self::SubnetReach => "May reach",
            Self::ServicePublicName => "Name for people",
            Self::ServiceSize => "Size",
            Self::SubnetRange => "Range",
            Self::SubnetName | Self::VlanName => "Name",
            Self::SubnetGateway => "Gateway",
            Self::VlanNumber => "Number",
            Self::Battery => "Battery, in watt-hours",
            Self::Watts => "Watts it draws",
            Self::ServiceName | Self::PersonName => "Name",
            Self::ServiceAddress => "Address",
            Self::ServiceNetwork => "Network",
            Self::ServicePort(_) => "Port",
            Self::ServicePortName(_) | Self::NeedNotes(_) => "What it is for",
            Self::ServiceVersion => "Version",
            Self::ServiceImage => "Container image",
            Self::ServiceProject => "Compose project",
            Self::ServiceContainer => "Container name",
            Self::ServiceData => "Its data",
            Self::ServiceBackup => "How it is backed up",
            Self::ServiceStart => "To start it again",
            Self::ServicePriority => "Priority, as your table says it",
            Self::ServiceNotes | Self::PersonNotes => "Notes",
            Self::PersonSize => "How many",
            Self::PersonRole => "What they do",
            Self::PersonContact => "How to reach them",
        }
    }

    fn placeholder(&self) -> &'static str {
        match self {
            Self::Address | Self::PortAddress(_) => "10.0.0.5",
            Self::Role => "What it is for",
            Self::Warranty => "2027-03-31",
            Self::Bandwidth | Self::PortSpeed(_) => "10G",
            Self::Vlans => "10, 20",
            Self::PortVlan(_) | Self::NativeVlan | Self::SubnetVlan | Self::VlanNumber => "10",
            Self::SubnetRange => "10.0.0.0/24",
            Self::SubnetGateway => "10.0.0.1",
            Self::Place => "Head office",
            Self::PlaceCode => "HQ",
            Self::PortMedia(_) => "RJ45, SFP+, LC",
            Self::ProjectName => "Untitled",
            Self::Battery | Self::Watts => "Not written down",
            Self::SpeedDown => "1G",
            Self::SpeedUp => "500M",
            Self::Hostname => "vault.lan",
            Self::System => "Debian 13",
            Self::Inside => "14 cores\n32 GB DDR5\n2x 2 TB NVMe",
            Self::Storage => "Volume 1, RAID 5, 33 TB",
            Self::WifiNames => "Guests on VISITORS",
            Self::PortTagged(_) => "20, 30",
            Self::VlanReach | Self::SubnetReach => "SERVERS, internet",
            Self::ServicePublicName => "photos.example.net",
            Self::ServiceSize => "4 TB",
            Self::ServiceAddress => "That of its host",
            Self::ServiceNetwork => "Servers",
            Self::ServicePort(_) => "443, or 53/udp",
            Self::ServicePortName(_) => "Web page",
            Self::ServiceVersion => "1.2.3",
            Self::ServiceImage => "library/postgres",
            Self::ServiceProject => "photos",
            Self::ServiceContainer => "photos-db",
            Self::ServiceData => "/srv/data",
            Self::ServiceBackup => "Every night at 01:00",
            Self::ServiceStart => "Write it down for a bad day",
            Self::ServiceNotes | Self::PersonNotes => "Anything the next person should know",
            Self::PersonSize => "1",
            Self::PersonContact => "Extension 12, or an address",
            _ => "",
        }
    }

    /// Whether it may run over several lines.
    fn long(&self) -> bool {
        matches!(
            self,
            Self::Notes
                | Self::Inside
                | Self::Storage
                | Self::WifiNames
                | Self::ProjectDescription
                | Self::PlaceNotes
                | Self::ServiceStart
                | Self::ServiceNotes
                | Self::PersonNotes
        )
    }

    /// Whether this value of it takes a field of several lines. One line would lose its line breaks
    /// and tabs with the next letter that is typed. Only a name is always one line.
    fn needs_lines(&self, value: &str) -> bool {
        let is_name = matches!(self.label(), "Name" | "Label");
        self.long() || !is_name && value.contains(['\n', '\r', '\t'])
    }

    /// Numbers, addresses and names of parts line up better in the mono face.
    fn mono(&self) -> bool {
        matches!(
            self,
            Self::Address
                | Self::Hostname
                | Self::PortTagged(_)
                | Self::SpeedDown
                | Self::SpeedUp
                | Self::ServicePublicName
                | Self::Serial
                | Self::AssetTag
                | Self::Warranty
                | Self::RackUnit
                | Self::PortName(_)
                | Self::PortSpeed(_)
                | Self::PortVlan(_)
                | Self::PortAddress(_)
                | Self::Bandwidth
                | Self::Vlans
                | Self::NativeVlan
                | Self::SubnetRange
                | Self::SubnetGateway
                | Self::SubnetVlan
                | Self::VlanNumber
                | Self::PlaceCode
                | Self::Battery
                | Self::Watts
                | Self::ServiceAddress
                | Self::ServicePort(_)
                | Self::ServiceVersion
                | Self::ServiceImage
                | Self::ServiceProject
                | Self::ServiceContainer
                | Self::ServiceData
                | Self::PersonSize
        )
    }

    /// The value now. `None` when what it belongs to is gone.
    pub fn read(&self, document: &Document, id: &Id) -> Option<String> {
        let id = id.as_str();
        let some = |text: &Option<String>| text.clone().unwrap_or_default();
        let number = |n: Option<u16>| n.map(|n| n.to_string()).unwrap_or_default();
        let service = || document.services.get(id);
        let person = || document.people.get(id);
        let port = |p: &Id| service()?.ports.iter().find(|o| o.id == *p);
        Some(match self {
            Self::ServiceName => service()?.name.clone(),
            Self::ServiceAddress => some(&service()?.address),
            Self::ServicePublicName => some(&service()?.public_name),
            Self::ServiceSize => some(&service()?.size),
            Self::ServiceNetwork => some(&service()?.network),
            Self::ServicePort(p) => port_words(port(p)?),
            Self::ServicePortName(p) => some(&port(p)?.name),
            Self::ServiceVersion => some(&service()?.version),
            Self::ServiceImage => some(&service()?.image),
            Self::ServiceProject => some(&service()?.project),
            Self::ServiceContainer => some(&service()?.container),
            Self::ServiceData => some(&service()?.data),
            Self::ServiceBackup => some(&service()?.backup),
            Self::ServiceStart => some(&service()?.start),
            Self::ServicePriority => some(&service()?.priority),
            Self::ServiceNotes => some(&service()?.notes),
            Self::NeedNotes(n) => {
                let needs = service().map(|s| &s.needs).or_else(|| Some(&person()?.needs))?;
                some(&needs.iter().find(|o| o.id == *n)?.notes)
            }
            Self::PersonName => person()?.name.clone(),
            Self::PersonSize => person()?.size.map(|n| n.to_string()).unwrap_or_default(),
            Self::PersonRole => some(&person()?.role),
            Self::PersonContact => some(&person()?.contact),
            Self::PersonNotes => some(&person()?.notes),
            Self::Watts => {
                let drawn = document.devices.get(id)?.watts;
                drawn.map(|w| w.to_string()).unwrap_or_default()
            }
            Self::Battery => {
                let held = document.devices.get(id)?.battery_wh;
                held.map(|wh| wh.to_string()).unwrap_or_default()
            }
            Self::ProjectName => document.project.name.clone(),
            Self::ProjectDescription => document.project.description.clone(),
            Self::LayerName => document.layers.get(id)?.name.clone(),
            Self::ViewName => document.views.get(id)?.name.clone(),
            Self::ZoneLabel => match &document.objects.get(id)?.content {
                ObjectContent::Shape { label, .. } => some(label),
                _ => return None,
            },
            Self::SubnetRange => document.subnets.get(id)?.cidr.clone(),
            Self::SubnetName => some(&document.subnets.get(id)?.name),
            Self::SubnetGateway => some(&document.subnets.get(id)?.gateway),
            Self::SubnetNotes => some(&document.subnets.get(id)?.notes),
            Self::SubnetVlan => document.subnets.get(id)?.vlan_id.map(|v| v.to_string()).unwrap_or_default(),
            Self::VlanNumber => document.vlans.get(id)?.vlan_id.to_string(),
            Self::VlanName => document.vlans.get(id)?.name.clone(),
            Self::VlanNotes => some(&document.vlans.get(id)?.notes),
            Self::LinkName => some(&document.links.get(id)?.name),
            Self::LinkType => some(&document.links.get(id)?.link_type),
            Self::Bandwidth => some(&document.links.get(id)?.bandwidth),
            Self::Vlans => some(&document.links.get(id)?.vlan),
            Self::NativeVlan => some(&document.links.get(id)?.native_vlan),
            Self::Lacp => some(&document.links.get(id)?.lacp),
            Self::Circuit => some(&document.links.get(id)?.circuit_id),
            Self::SpeedDown => some(&document.links.get(id)?.speed_down),
            Self::SpeedUp => some(&document.links.get(id)?.speed_up),
            Self::SubnetReach => typed::reach_words(document, document.subnets.get(id)?.may_reach.as_ref()),
            Self::VlanReach => typed::reach_words(document, document.vlans.get(id)?.may_reach.as_ref()),
            Self::WifiNames => typed::wifi_lines(document, document.devices.get(id)?),
            Self::PortTagged(p) => {
                let own = document.devices.get(id)?.interface(p.as_str())?;
                own.tagged_vlans.iter().map(u16::to_string).collect::<Vec<_>>().join(", ")
            }
            Self::PlaceName => document.locations.get(id)?.name.clone(),
            Self::PlaceCode => some(&document.locations.get(id)?.code),
            Self::PlaceNotes => some(&document.locations.get(id)?.notes),
            Self::RackName => document.racks.get(id)?.name.clone(),
            Self::RackSite => some(&document.racks.get(id)?.site),
            Self::RackNotes => some(&document.racks.get(id)?.notes),
            Self::PortMedia(p) => some(&document.devices.get(id)?.interface(p.as_str())?.kind),
            Self::PortNotes(p) => some(&document.devices.get(id)?.interface(p.as_str())?.notes),
            Self::PortName(p) => document.devices.get(id)?.interface(p.as_str())?.name.clone(),
            Self::PortSpeed(p) => some(&document.devices.get(id)?.interface(p.as_str())?.speed),
            Self::PortVlan(p) => number(document.devices.get(id)?.interface(p.as_str())?.vlan),
            Self::PortAddress(p) => some(&document.devices.get(id)?.interface(p.as_str())?.ip),
            _ => {
                let d = document.devices.get(id)?;
                match self {
                    Self::Name => d.name.clone(),
                    Self::Vendor => some(&d.vendor),
                    Self::Model => some(&d.model),
                    Self::Role => some(&d.role),
                    Self::Address => some(&d.management_ip),
                    Self::Serial => some(&d.serial),
                    Self::Hostname => some(&d.hostname),
                    Self::System => some(&d.system),
                    Self::Inside => typed::hardware_lines(d),
                    Self::Storage => typed::pool_lines(d),
                    Self::AssetTag => some(&d.asset_tag),
                    Self::Owner => some(&d.owner),
                    Self::Warranty => some(&d.warranty_expiry),
                    Self::Place => some(&d.location),
                    Self::RackUnit => d.ru.map(|n| n.to_string()).unwrap_or_default(),
                    _ => some(&d.notes),
                }
            }
        })
    }

    /// Writes what was typed. Text that cannot be the value yet, such as half a
    /// number, changes nothing.
    pub fn write(&self, document: &mut Document, id: &Id, text: &str) {
        let id = id.as_str();
        let value = filled(text);
        // Notes keep their spaces and blank lines while they are typed.
        let as_typed = (!text.is_empty()).then(|| text.to_owned());
        fn device(document: &mut Document, id: &str, edit: impl FnOnce(&mut Device)) {
            document.devices.update(id, edit);
        }
        fn link(document: &mut Document, id: &str, edit: impl FnOnce(&mut Link)) {
            document.links.update(id, edit);
        }
        fn port(document: &mut Document, id: &str, port: &Id, edit: impl FnOnce(&mut Interface)) {
            document.devices.update(id, |d| {
                if let Some(p) = d.interfaces.iter_mut().find(|i| i.id == *port) {
                    edit(p);
                }
            });
        }
        // What somebody has written is no suggestion any more.
        fn service(document: &mut Document, id: &str, field: &str, edit: impl FnOnce(&mut Service)) {
            document.services.update(id, |s| {
                s.suggested.retain(|f| f != field);
                edit(s);
            });
        }
        fn service_port(document: &mut Document, id: &str, port: &Id, edit: impl FnOnce(&mut ServicePort)) {
            service(document, id, "", |s| {
                if let Some(p) = s.ports.iter_mut().find(|p| p.id == *port) {
                    p.suggested = None;
                    edit(p);
                }
            });
        }
        fn person(document: &mut Document, id: &str, edit: impl FnOnce(&mut Person)) {
            document.people.update(id, edit);
        }
        /// A number from 1 to 4094, or none for blank text. `Err` leaves it alone.
        fn vlan(text: &str) -> Result<Option<u16>, ()> {
            match text.trim() {
                "" => Ok(None),
                text => text.parse().ok().filter(|v| (1..=4094).contains(v)).map(Some).ok_or(()),
            }
        }
        match self {
            Self::Watts => {
                let drawn = text.trim().parse::<f64>().ok().filter(|w| *w >= 0. && *w <= 1e6);
                if drawn.is_some() || text.trim().is_empty() {
                    device(document, id, |d| d.watts = drawn);
                }
            }
            Self::Battery => {
                let held = text.trim().parse::<f64>().ok().filter(|wh| *wh > 0. && *wh <= 1e7);
                if held.is_some() || text.trim().is_empty() {
                    device(document, id, |d| d.battery_wh = held);
                }
            }
            Self::ServiceName => service(document, id, "name", |s| s.name = text.to_owned()),
            Self::ServiceAddress => service(document, id, "address", |s| s.address = value),
            Self::ServiceNetwork => service(document, id, "network", |s| s.network = as_typed),
            Self::ServicePublicName => service(document, id, "publicName", |s| s.public_name = value),
            Self::ServiceSize => service(document, id, "size", |s| s.size = value),
            Self::ServicePort(p) => match read_port(text) {
                Some((first, last, inside, protocol)) => service_port(document, id, p, |port| {
                    (port.port, port.to, port.inside, port.protocol) = (Some(first), last, inside, protocol);
                }),
                None if value.is_none() => service_port(document, id, p, |port| {
                    (port.port, port.to, port.inside) = (None, None, None);
                }),
                None => {}
            },
            Self::ServicePortName(p) => service_port(document, id, p, |port| port.name = as_typed),
            Self::ServiceVersion => service(document, id, "version", |s| s.version = value),
            Self::ServiceImage => service(document, id, "image", |s| s.image = value),
            Self::ServiceProject => service(document, id, "project", |s| s.project = value),
            Self::ServiceContainer => service(document, id, "container", |s| s.container = value),
            Self::ServiceData => service(document, id, "data", |s| s.data = as_typed),
            Self::ServiceBackup => service(document, id, "backup", |s| s.backup = as_typed),
            Self::ServiceStart => service(document, id, "start", |s| s.start = as_typed),
            Self::ServicePriority => service(document, id, "priority", |s| s.priority = value),
            Self::ServiceNotes => service(document, id, "notes", |s| s.notes = as_typed),
            Self::NeedNotes(n) => {
                let write = |needs: &mut Vec<Need>| {
                    if let Some(need) = needs.iter_mut().find(|o| o.id == *n) {
                        (need.notes, need.suggested) = (as_typed.clone(), None);
                    }
                };
                if document.services.update(id, |s| write(&mut s.needs)).is_none() {
                    person(document, id, |p| write(&mut p.needs));
                }
            }
            Self::PersonName => person(document, id, |p| p.name = text.to_owned()),
            Self::PersonSize => {
                let size = text.trim().parse::<u32>().ok().filter(|n| (1..=1_000_000).contains(n));
                if size.is_some() || text.trim().is_empty() {
                    person(document, id, |p| {
                        p.size = size;
                        // One or many is all that makes a team.
                        if PersonKind::ALL.contains(&p.kind) {
                            let team = size.is_some_and(|n| n > 1);
                            p.kind = if team { PersonKind::Team } else { PersonKind::Person };
                        }
                    });
                }
            }
            Self::PersonRole => person(document, id, |p| p.role = as_typed),
            Self::PersonContact => person(document, id, |p| p.contact = as_typed),
            Self::PersonNotes => person(document, id, |p| p.notes = as_typed),
            Self::ProjectName => document.project.name = text.trim_start().to_owned(),
            Self::ProjectDescription => document.project.description = text.to_owned(),
            Self::LayerName => drop(document.layers.update(id, |l| l.name = text.to_owned())),
            Self::ViewName => drop(document.views.update(id, |v| v.name = text.to_owned())),
            Self::ZoneLabel => {
                document.objects.update(id, |o| {
                    if let ObjectContent::Shape { label, .. } = &mut o.content {
                        *label = as_typed;
                    }
                });
            }
            Self::SubnetRange => {
                document.subnets.update(id, |s| s.cidr = text.trim().to_owned());
            }
            Self::SubnetName => drop(document.subnets.update(id, |s| s.name = as_typed)),
            Self::SubnetGateway => drop(document.subnets.update(id, |s| s.gateway = value)),
            Self::SubnetNotes => drop(document.subnets.update(id, |s| s.notes = as_typed)),
            Self::SubnetVlan => {
                if let Ok(vlan) = vlan(text) {
                    document.subnets.update(id, |s| s.vlan_id = vlan.map(i64::from));
                }
            }
            Self::VlanNumber => {
                if let Ok(Some(number)) = vlan(text) {
                    document.vlans.update(id, |v| v.vlan_id = i64::from(number));
                }
            }
            Self::VlanName => drop(document.vlans.update(id, |v| v.name = text.to_owned())),
            Self::VlanNotes => drop(document.vlans.update(id, |v| v.notes = as_typed)),
            Self::LinkName => link(document, id, |l| l.name = value),
            Self::LinkType => link(document, id, |l| l.link_type = value),
            Self::Bandwidth => link(document, id, |l| l.bandwidth = value),
            Self::Vlans => link(document, id, |l| l.vlan = value),
            Self::NativeVlan => link(document, id, |l| l.native_vlan = value),
            Self::Lacp => link(document, id, |l| l.lacp = value),
            Self::Circuit => link(document, id, |l| l.circuit_id = value),
            Self::PlaceName => drop(document.locations.update(id, |l| l.name = text.to_owned())),
            Self::PlaceCode => drop(document.locations.update(id, |l| l.code = value)),
            Self::PlaceNotes => drop(document.locations.update(id, |l| l.notes = as_typed)),
            Self::RackName => drop(document.racks.update(id, |r| r.name = text.to_owned())),
            Self::RackSite => drop(document.racks.update(id, |r| r.site = value)),
            Self::RackNotes => drop(document.racks.update(id, |r| r.notes = as_typed)),
            Self::PortMedia(p) => port(document, id, p, |i| i.kind = value),
            Self::PortNotes(p) => port(document, id, p, |i| i.notes = as_typed),
            Self::PortName(p) => port(document, id, p, |i| i.name = text.to_owned()),
            Self::PortSpeed(p) => port(document, id, p, |i| i.speed = value),
            Self::PortAddress(p) => port(document, id, p, |i| i.ip = value),
            Self::PortVlan(p) => {
                if let Ok(vlan) = vlan(text) {
                    port(document, id, p, |i| i.vlan = vlan);
                }
            }
            Self::Name => device(document, id, |d| d.name = text.to_owned()),
            Self::Vendor => device(document, id, |d| d.vendor = value),
            Self::Model => device(document, id, |d| d.model = value),
            Self::Role => device(document, id, |d| d.role = value),
            Self::Address => device(document, id, |d| d.management_ip = value),
            Self::Serial => device(document, id, |d| d.serial = value),
            Self::Hostname => device(document, id, |d| d.hostname = value),
            Self::System => device(document, id, |d| d.system = value),
            Self::Inside => device(document, id, |d| typed::set_hardware(d, text)),
            Self::Storage => device(document, id, |d| typed::set_pools(d, text)),
            Self::WifiNames => typed::set_wifi(document, id, text),
            Self::SubnetReach => {
                if let Ok(reach) = typed::read_reach(document, text) {
                    document.subnets.update(id, |s| s.may_reach = reach);
                }
            }
            Self::VlanReach => {
                if let Ok(reach) = typed::read_reach(document, text) {
                    document.vlans.update(id, |v| v.may_reach = reach);
                }
            }
            Self::SpeedDown => link(document, id, |l| l.speed_down = value),
            Self::SpeedUp => link(document, id, |l| l.speed_up = value),
            Self::PortTagged(p) => {
                if let Some(all) = read_tags(text) {
                    port(document, id, p, |i| i.tagged_vlans = all);
                }
            }
            Self::AssetTag => device(document, id, |d| d.asset_tag = value),
            Self::Owner => device(document, id, |d| d.owner = value),
            Self::Warranty => device(document, id, |d| d.warranty_expiry = value),
            // The words stand beside the place in the tree, and never clear it.
            Self::Place => device(document, id, |d| d.location = value),
            Self::Notes => device(document, id, |d| d.notes = as_typed),
            Self::RackUnit => {
                let unit: Option<i32> = text.trim().parse().ok().filter(|n| (1..=1000).contains(n));
                if unit.is_some() {
                    device(document, id, |d| d.ru = unit);
                }
            }
        }
    }

    /// Whether it takes a number only, so that what cannot be one is never written.
    fn is_figure(&self) -> bool {
        matches!(
            self,
            Self::Watts
                | Self::Battery
                | Self::PersonSize
                | Self::PortVlan(_)
                | Self::SubnetVlan
                | Self::VlanNumber
                | Self::ServicePort(_)
        )
    }

    /// What is wrong with the text, in words, or `None` when it is fine.
    pub fn complaint(&self, document: &Document, id: &Id, text: &str) -> Option<String> {
        let text = text.trim();
        if text.is_empty() {
            return match self {
                // A line or a VPN of which only the name is known.
                Self::SubnetRange
                    if document
                        .subnets
                        .get(id.as_str())
                        .is_some_and(|s| s.vlan_id.is_none() && s.name.is_some()) =>
                {
                    None
                }
                Self::SubnetRange => Some("Write a range, such as 10.0.0.0/24.".into()),
                Self::VlanNumber => Some("Write a number from 1 to 4094.".into()),
                Self::PlaceName => Some("Give this place a name.".into()),
                Self::RackName => Some("Give this rack a name.".into()),
                Self::ServiceName | Self::PersonName => Some("Give it a name.".into()),
                _ => None,
            };
        }
        match self {
            Self::Address | Self::PortAddress(_) => {
                (!is_valid_address(text)).then(|| "Write an address, such as 10.0.0.5.".into())
            }
            Self::ServicePort(_) => read_port(text).is_none().then(|| {
                "Write a port from 1 to 65535, such as 443, 53/udp, 8000-8010, or 8080:80 for another inside a container.".into()
            }),
            Self::PersonSize => {
                let good = text.parse::<u32>().is_ok_and(|n| (1..=1_000_000).contains(&n));
                (!good).then(|| "Write how many they are, such as 8.".into())
            }
            Self::Watts => {
                let good = text.parse::<f64>().is_ok_and(|w| (0. ..=1e6).contains(&w));
                (!good).then(|| "Write a number of watts, such as 45. It is on its label or its data sheet.".into())
            }
            Self::Battery => {
                let good = text.parse::<f64>().is_ok_and(|wh| wh > 0. && wh <= 1e7);
                (!good).then(|| "Write a number of watt-hours, such as 432. It is on its data sheet.".into())
            }
            Self::VlanReach | Self::SubnetReach => typed::read_reach(document, text)
                .err()
                .map(|name| format!("There is no network called {name}.")),
            Self::PortTagged(_) => {
                read_tags(text).is_none().then(|| "Write their numbers, such as 20, 30.".into())
            }
            Self::SubnetRange => text.parse::<Cidr>().err().map(|e| e.to_string()),
            Self::SubnetGateway => {
                let Some(ip) = parse_ip(text) else {
                    return Some("Write an address, such as 10.0.0.1.".into());
                };
                let range = Cidr::parse(&document.subnets.get(id.as_str())?.cidr)?;
                let hosts = range.hosts();
                (!hosts.contains(ip))
                    .then(|| format!("Use an address from {} to {}.", hosts.first, hosts.last))
            }
            Self::PortVlan(_) | Self::SubnetVlan | Self::VlanNumber | Self::NativeVlan => {
                let good = text.parse::<u16>().is_ok_and(|v| (1..=4094).contains(&v));
                (!good).then(|| "VLANs are numbered from 1 to 4094.".into())
            }
            Self::Warranty => (!is_date(text)).then(|| "Write the date as 2027-03-31.".into()),
            Self::RackUnit => {
                let good = text.parse::<i32>().is_ok_and(|n| (1..=1000).contains(&n));
                (!good).then(|| "Write a rack unit, counting from 1 at the bottom.".into())
            }
            _ => None,
        }
    }

    /// The value shared by several things, or `None` when they differ.
    pub fn shared(&self, document: &Document, ids: &[Id]) -> Option<String> {
        let mut values = ids.iter().filter_map(|id| self.read(document, id));
        let first = values.next()?;
        values.all(|v| v == first).then_some(first)
    }
}

/// Whether this is a day there is, written as 2027-03-31.
pub(crate) fn is_date(text: &str) -> bool {
    let figures = text
        .bytes()
        .enumerate()
        .all(|(i, b)| if [4, 7].contains(&i) { b == b'-' } else { b.is_ascii_digit() });
    let part = |r| text.get(r).and_then(|p: &str| p.parse::<u16>().ok()).unwrap_or_default();
    let (year, month, day) = (part(0..4), part(5..7) as u8, part(8..10) as u8);
    let month = time::Month::try_from(month);
    text.len() == 10
        && figures
        && month.is_ok_and(|m| time::Date::from_calendar_date(year.into(), m, day).is_ok())
}

/// How high a field of several lines is.
pub(crate) const TALL: Pixels = px(72.);

/// How a field is set out.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    /// Under its name, as in the inspector.
    Labelled,
    /// By itself, as in a table.
    Bare,
}

/// A field for a text, of one line or of several.
#[derive(Clone)]
pub(crate) enum TextField {
    Line(Entity<InputState>),
    Area(Entity<TextareaState>),
}

impl TextField {
    pub(crate) fn value(&self, cx: &App) -> SharedString {
        match self {
            Self::Line(state) => state.read(cx).value(),
            Self::Area(state) => state.read(cx).value(),
        }
    }

    pub(crate) fn set(&self, value: String, window: &mut Window, cx: &mut App) {
        match self {
            Self::Line(state) => state.update(cx, |s, cx| s.set_value(value, window, cx)),
            Self::Area(state) => state.update(cx, |s, cx| s.set_value(value, window, cx)),
        }
    }

    fn hint(&self, hint: &'static str, window: &mut Window, cx: &mut App) {
        match self {
            Self::Line(state) => state.update(cx, |s, cx| s.set_placeholder(hint, window, cx)),
            Self::Area(state) => state.update(cx, |s, cx| s.set_placeholder(hint, window, cx)),
        }
    }

    pub(crate) fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self {
            Self::Line(state) => state.focus_handle(cx),
            Self::Area(state) => state.focus_handle(cx),
        }
    }
}

pub struct FieldInput {
    session: Entity<Session>,
    field: Field,
    ids: Vec<Id>,
    /// Unique to the field and what it belongs to. Its typing is one undo step.
    key: String,
    input: TextField,
    frame: Frame,
    differs: bool,
    /// What it said before somebody began to type, for each of them.
    before: Option<Vec<String>>,
    typing: Subscription,
    _edits: Subscription,
}

impl FieldInput {
    fn new(
        session: Entity<Session>,
        field: Field,
        ids: Vec<Id>,
        key: String,
        frame: Frame,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let value = field.shared(session.read(cx).document(), &ids);
        let differs = value.is_none();
        let hint = hint(&field, frame, differs, session.read(cx).document(), &ids);
        let value = value.unwrap_or_default();
        let (input, typing) = Self::filled(field.needs_lines(&value), value, hint, window, cx);
        let edits = cx.subscribe_in(&session, window, |this, _, event: &Event, window, cx| {
            if matches!(event, Event::Edited) {
                this.reload(false, window, cx);
            }
        });
        Self { session, field, ids, key, input, frame, differs, before: None, typing, _edits: edits }
    }

    /// A new field with this in it.
    fn filled(
        long: bool,
        value: String,
        hint: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (TextField, Subscription) {
        if long {
            let state = cx.new(|cx| TextareaState::new(window, cx).placeholder(hint).default_value(value));
            let typing =
                cx.subscribe_in(&state, window, |this, _, event, window, cx| this.heard(event, window, cx));
            (TextField::Area(state), typing)
        } else {
            let state = cx.new(|cx| InputState::new(window, cx).placeholder(hint).default_value(value));
            let typing =
                cx.subscribe_in(&state, window, |this, _, event, window, cx| this.heard(event, window, cx));
            (TextField::Line(state), typing)
        }
    }

    fn heard(&mut self, event: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            InputEvent::Change => self.typed(window, cx),
            InputEvent::PressEnter { .. } if matches!(self.input, TextField::Area(_)) => {}
            InputEvent::Blur | InputEvent::PressEnter { .. } => {
                self.session.update(cx, |session, cx| session.finish_typing(cx));
                let before = self.before.take();
                if let (Field::VlanNumber, Some(before)) = (&self.field, before) {
                    self.session.update(cx, |session, _| {
                        for (id, was) in self.ids.iter().zip(before) {
                            if let Some(was) = nexmap_engine::port_vlan::parse_vlan(&was) {
                                // Of two changes in a row it is the first that the rest still says.
                                let Some(now) = session.document().vlans.get(id.as_str()).map(|v| v.vlan_id)
                                else {
                                    continue;
                                };
                                let Some(now) = u16::try_from(now).ok().filter(|now| *now != was) else {
                                    continue;
                                };
                                let first = session.renumbered.get(id).filter(|(first, then)| {
                                    *then == was
                                        && nexmap_plan::vlan_moves::still_on(session.document(), *first)
                                            != Default::default()
                                });
                                let first = first.map_or(was, |(first, _)| *first);
                                session.renumbered.insert(id.clone(), (first, now));
                            }
                        }
                    });
                }
                secrets::left_field(&self.input.value(cx), cx);
                self.reload(true, window, cx);
            }
            InputEvent::Focus => {
                secrets::came_to(&self.input.value(cx), cx);
                cx.notify();
            }
        }
    }

    /// Writes a text in place of the one that is there.
    fn write(&mut self, label: &str, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (field, ids) = (self.field.clone(), self.ids.clone());
        self.session.update(cx, |session, cx| {
            session.edit(label, cx, |document| {
                for id in &ids {
                    field.write(document, id, text);
                }
            })
        });
        self.input.set(text.to_owned(), window, cx);
        cx.notify();
    }

    fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.input.focus_handle(cx).is_focused(window)
    }

    fn typed(&mut self, window: &Window, cx: &mut Context<Self>) {
        // Setting the text from the design also counts as a change, but not one to write back.
        if !self.is_focused(window, cx) {
            return;
        }
        let text = self.input.value(cx);
        let (field, ids) = (self.field.clone(), self.ids.clone());
        let document = self.session.read(cx).document();
        let before = self.before.get_or_insert_with(|| {
            ids.iter().map(|id| field.read(document, id).unwrap_or_default()).collect()
        });
        // 500 on the way to 5000 is a number too, but nobody meant it.
        let undone =
            field.is_figure() && ids.first().is_some_and(|id| field.complaint(document, id, &text).is_some());
        self.session.update(cx, |session, cx| {
            session.type_in(&self.key, field.label(), cx, |document| {
                for (id, before) in ids.iter().zip(before.iter()) {
                    field.write(document, id, if undone { before } else { &text });
                }
            });
        });
        cx.notify();
    }

    /// Shows the design's value, unless the person is in the middle of typing.
    fn reload(&mut self, force: bool, window: &mut Window, cx: &mut Context<Self>) {
        let value = self.field.shared(self.session.read(cx).document(), &self.ids);
        let differs = value.is_none();
        let hint = hint(&self.field, self.frame, differs, self.session.read(cx).document(), &self.ids);
        if differs != self.differs {
            self.differs = differs;
            self.input.hint(hint, window, cx);
        }
        let (value, now) = (value.unwrap_or_default(), self.input.value(cx));
        let typing = self.is_focused(window, cx) && !force;
        // Text that could not be the value stays, with what is wrong with it.
        let wrong = force
            && self
                .ids
                .first()
                .is_some_and(|id| self.field.complaint(self.session.read(cx).document(), id, &now).is_some());
        if value != now.as_ref() && !typing && !wrong {
            let one_line = matches!(self.input, TextField::Line(_));
            if one_line && !self.is_focused(window, cx) && self.field.needs_lines(&value) {
                (self.input, self.typing) = Self::filled(true, value, hint, window, cx);
            } else {
                self.input.set(value, window, cx);
            }
        }
        cx.notify();
    }
}

impl Focusable for FieldInput {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Render for FieldInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.is_focused(window, cx);
        let text = self.input.value(cx);
        let document = self.session.read(cx).document();
        let problem = self.ids.first().and_then(|id| self.field.complaint(document, id, &text));
        let this = cx.entity().downgrade();
        let told = if focused {
            None
        } else {
            secrets::hint("take-out", &text, cx, move |text, window, cx| {
                let _ = this.update(cx, |this, cx| this.write("Take out a password", &text, window, cx));
            })
        };
        let bad = Signal::of(cx).bad;
        let (name, mono, bare) = (self.field.label(), self.field.mono(), self.frame == Frame::Bare);
        let input = match &self.input {
            TextField::Line(state) => Input::new(state)
                .small()
                .aria_label(name)
                .when(bare, |el| el.appearance(false).px_1())
                .when(mono, |el| el.font_family(MONO).text_xs())
                .when(problem.is_some(), |el| el.border_color(bad))
                .into_any_element(),
            TextField::Area(state) => {
                let area = Textarea::new(state).h(TALL).aria_label(name).text_sm();
                // It goes in as it is, and is looked at when the field is left.
                let paste = cx.listener(|_, _: &keys_of::Paste, _, cx| secrets::pasted(cx));
                tab_leaves(area).capture_action(paste).into_any_element()
            }
        };
        match self.frame {
            Frame::Labelled => div()
                .debug_selector(move || format!("field-{name}"))
                .flex()
                .flex_col()
                .gap_1()
                .min_w_0()
                .flex_1()
                .child(eyebrow(self.field.label(), cx))
                .child(input)
                .children(problem.map(|p| div().text_xs().text_color(bad).child(p)))
                .children(told),
            Frame::Bare => {
                let theme = cx.theme();
                let (hover, radius) = (theme.input, theme.radius);
                let edge = match (problem.is_some(), focused) {
                    (true, _) => bad,
                    (_, true) => theme.ring,
                    _ => transparent_black(),
                };
                let frame = div()
                    .rounded(radius)
                    .border_1()
                    .border_color(edge)
                    .when(!focused && problem.is_none(), |el| el.hover(|el| el.border_color(hover)))
                    .child(input);
                div()
                    .w_full()
                    .min_w_0()
                    .child(frame)
                    .children(problem.map(|p| div().text_xs().whitespace_nowrap().text_color(bad).child(p)))
                    .children(told)
            }
        }
    }
}

/// An example beside a labelled field. In a table it would look like a value.
fn hint(field: &Field, frame: Frame, differs: bool, document: &Document, ids: &[Id]) -> &'static str {
    use nexmap_model::DeviceType::*;
    // Cores and an operating system are no example for a telephone.
    let is_computer = |id: &Id| {
        document.devices.get(id.as_str()).is_some_and(|d| {
            matches!(
                d.device_type,
                Server | Nas | Storage | EndUser | Laptop | Vm | Container | VideoRecorder
            )
        })
    };
    match (differs, frame) {
        (true, _) => "They differ",
        (_, Frame::Bare) => "–",
        _ if matches!(field, Field::Inside | Field::System) && !ids.iter().any(is_computer) => "",
        _ => field.placeholder(),
    }
}

fn key_for(field: &Field, ids: &[Id]) -> String {
    let mut hasher = DefaultHasher::new();
    ids.hash(&mut hasher);
    format!("{field:?}/{:x}", hasher.finish())
}

/// A text field for one value of one or more things.
pub fn field(
    session: &Entity<Session>,
    field: Field,
    ids: &[Id],
    window: &mut Window,
    cx: &mut App,
) -> Entity<FieldInput> {
    framed(session, field, ids, Frame::Labelled, window, cx)
}

/// The same field without its name, for a table that already says it above.
pub fn cell(
    session: &Entity<Session>,
    field: Field,
    id: &Id,
    window: &mut Window,
    cx: &mut App,
) -> Entity<FieldInput> {
    framed(session, field, std::slice::from_ref(id), Frame::Bare, window, cx)
}

fn framed(
    session: &Entity<Session>,
    field: Field,
    ids: &[Id],
    frame: Frame,
    window: &mut Window,
    cx: &mut App,
) -> Entity<FieldInput> {
    let key = key_for(&field, ids);
    window.use_keyed_state(ElementId::Name(key.clone().into()), cx, |window, cx| {
        FieldInput::new(session.clone(), field, ids.to_vec(), key, frame, window, cx)
    })
}

/// Something to choose from a menu.
#[derive(Clone)]
pub struct Pick {
    pub key: SharedString,
    pub label: SharedString,
    pub icon: Option<nexmap_art::Icon>,
    /// Other words that find it in a long list.
    pub also: SharedString,
}

impl Pick {
    pub fn new(key: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self { key: key.into(), label: label.into(), icon: None, also: "".into() }
    }
}

/// More choices than this are found by typing.
const SHORT: usize = 12;

/// A named button that opens a menu of choices. `now` is the key of the present
/// choice, or `None` when several things differ.
pub fn choice(
    id: impl Into<ElementId>,
    label: &'static str,
    now: Option<SharedString>,
    picks: Vec<Pick>,
    cx: &App,
    choose: impl Fn(&SharedString, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .min_w_0()
        .flex_1()
        .child(eyebrow(label, cx))
        .child(chooser(id, label, now, picks, choose))
}

pub fn chooser(
    id: impl Into<ElementId>,
    label: &'static str,
    now: Option<SharedString>,
    picks: Vec<Pick>,
    choose: impl Fn(&SharedString, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let shown = match &now {
        None => "They differ".into(),
        Some(key) => picks.iter().find(|p| p.key == *key).map_or_else(|| key.clone(), |p| p.label.clone()),
    };
    let shown = if shown.is_empty() { "Not set".into() } else { shown };
    let id = id.into();
    let button = Button::new(id.clone())
        .outline()
        .small()
        .w_full()
        .justify_between()
        .label(shown.clone())
        .dropdown_caret(true)
        .accessibility_label(format!("{label}: {shown}"))
        .disabled(picks.is_empty());
    if picks.len() > SHORT {
        return LongChooser { id, button, now, picks, choose: Rc::new(choose) }.into_any_element();
    }
    button
        .dropdown_menu(move |menu, _, _| {
            let menu = menu.min_w(px(180.)).max_h(px(320.)).scrollable(picks.len() > 9);
            picks.iter().fold(menu, |menu, pick| {
                let (key, choose) = (pick.key.clone(), choose.clone());
                menu.item(
                    PopupMenuItem::new(pick.label.clone())
                        .checked(now.as_ref() == Some(&pick.key))
                        .on_click(move |_, window, cx| choose(&key, window, cx)),
                )
            })
        })
        .into_any_element()
}

type Choose = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

/// The same button over a list to type in.
#[derive(IntoElement)]
struct LongChooser {
    id: ElementId,
    button: Button,
    now: Option<SharedString>,
    picks: Vec<Pick>,
    choose: Choose,
}

impl RenderOnce for LongChooser {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, button, now, picks, choose } = self;
        let open = window.use_keyed_state(id, cx, |_, _| None::<(Entity<Picker>, Subscription)>);
        let list = open.read(cx).as_ref().map(|(picker, _)| {
            deferred(
                anchored()
                    .anchor(Anchor::TopRight)
                    .snap_to_window_with_margin(px(8.))
                    .child(div().pt(px(4.)).child(picker.clone())),
            )
            .with_priority(1)
        });
        div()
            .relative()
            .w_full()
            .child(button.on_click(move |_, window, cx| {
                let choices = picks
                    .iter()
                    .map(|pick| Choice {
                        key: pick.key.clone(),
                        icon: pick.icon,
                        title: pick.label.clone(),
                        detail: "".into(),
                        also: pick.also.to_lowercase(),
                        deep: false,
                    })
                    .collect();
                let now = now.clone().unwrap_or_default();
                let picker = cx.new(|cx| {
                    Picker::new(choices, "Type to find it", "Nothing here is called that.", window, cx)
                        .starting_at(&now)
                });
                let before = window.focused(cx);
                picker.update(cx, |picker, cx| picker.focus(window, cx));
                let (choose, shut) = (choose.clone(), open.downgrade());
                let heard = window.subscribe(&picker, cx, move |_, event: &PickerEvent, window, cx| {
                    if let Some(before) = &before {
                        before.focus(window, cx);
                    }
                    let _ = shut.update(cx, |open, cx| {
                        *open = None;
                        cx.notify();
                    });
                    if let PickerEvent::Picked(key) = event {
                        choose(key, window, cx);
                    }
                });
                open.update(cx, |open, cx| {
                    *open = Some((picker, heard));
                    cx.notify();
                });
            }))
            .child(div().absolute().top_full().right_0().children(list))
    }
}

/// A small quiet icon button, with its name for the tooltip and screen readers.
pub fn icon_button(id: impl Into<ElementId>, glyph: nexmap_art::Icon, name: &'static str) -> Button {
    Button::new(id).ghost().small().icon(crate::assets::icon(glyph)).tooltip(name).accessibility_label(name)
}

#[cfg(test)]
mod tests {
    use nexmap_model::{Device, DeviceType, Document, Id, Interface, Protocol, Service, ServicePort};

    use super::Field;

    #[test]
    fn half_a_number_changes_nothing() {
        let mut document = Document::new("Test");
        let layer = document.layers.at(0).unwrap().id.clone();
        let mut device = Device::new(DeviceType::Switch, 0., 0., layer);
        device.interfaces.push(Interface { vlan: Some(20), ..Interface::new("Gi0/1") });
        let (id, port) = (device.id.clone(), device.interfaces[0].id.clone());
        document.devices.insert(device);
        let field = Field::PortVlan(port);
        for bad in ["0", "4095", "abc", "2x"] {
            field.write(&mut document, &id, bad);
            assert_eq!(field.read(&document, &id).as_deref(), Some("20"));
            assert!(field.complaint(&document, &id, bad).is_some());
        }
        field.write(&mut document, &id, "");
        assert_eq!(field.read(&document, &id).as_deref(), Some(""));
    }

    #[test]
    fn a_port_of_a_service_is_read_as_it_is_written() {
        let mut document = Document::new("Test");
        let port = ServicePort::new(443, Protocol::Tcp);
        let own = Service { ports: vec![port.clone()], ..Service::new("Web") };
        let id = own.id.clone();
        document.services.insert(own);
        let field = Field::ServicePort(port.id);
        for (typed, shown) in [
            ("53/udp", "53/udp"),
            (" 8000 - 8010 ", "8000-8010"),
            ("8080:80", "8080:80"),
            ("8080:80/TCP", "8080:80"),
            ("", ""),
        ] {
            field.write(&mut document, &id, typed);
            assert_eq!(field.read(&document, &id).as_deref(), Some(shown));
            assert_eq!(field.complaint(&document, &id, typed), None);
        }
        field.write(&mut document, &id, "22");
        for bad in ["0", "70000", "80/icmp", "90-80", "a", "80:", "-"] {
            field.write(&mut document, &id, bad);
            assert_eq!(field.read(&document, &id).as_deref(), Some("22"), "{bad}");
            assert!(field.complaint(&document, &id, bad).is_some(), "{bad}");
        }
    }

    #[test]
    fn values_that_differ_have_no_shared_value() {
        let mut document = Document::new("Test");
        let layer = document.layers.at(0).unwrap().id.clone();
        let mut ids = Vec::new();
        for vendor in ["Cisco", "Arista"] {
            let device = Device::new(DeviceType::Switch, 0., 0., layer.clone());
            ids.push(device.id.clone());
            document.devices.insert(Device { vendor: Some(vendor.into()), ..device });
        }
        assert_eq!(Field::Vendor.shared(&document, &ids), None);
        assert_eq!(Field::Role.shared(&document, &ids).as_deref(), Some(""));
    }

    #[test]
    fn writing_a_location_in_words_keeps_the_place() {
        let mut document = Document::new("Test");
        let layer = document.layers.at(0).unwrap().id.clone();
        let mut device = Device::new(DeviceType::Switch, 0., 0., layer);
        device.location_id = Some("room".into());
        let id = device.id.clone();
        document.devices.insert(device);
        for words in ["Behind the desk", ""] {
            Field::Place.write(&mut document, &id, words);
            assert_eq!(Field::Place.read(&document, &id).as_deref(), Some(words));
            assert_eq!(document.devices.get(id.as_str()).unwrap().location_id, Some("room".into()));
        }
    }

    #[test]
    fn dates_are_checked() {
        let document = Document::new("Test");
        let wrong = |text: &str| Field::Warranty.complaint(&document, &Id::new(), text).is_some();
        assert!(!wrong("2027-03-31") && !wrong(""));
        assert!(wrong("31/03/2027") && wrong("2027-13-01") && wrong("2027-3-1") && wrong("ééééé"));
        assert!(wrong("2027-02-29") && !wrong("2028-02-29") && wrong("2027-04-31") && wrong("2027-04-30-1"));
    }

    /// A VPN has no VLAN to say it for. A line of its own has only a name.
    #[test]
    fn a_network_without_a_vlan_says_what_it_may_reach() {
        let mut d = Document::new("VPN");
        d.vlans.insert(nexmap_model::Vlan::new(30, "SERVERS"));
        let vpn =
            nexmap_model::Subnet { name: Some("VPN".into()), ..nexmap_model::Subnet::new("10.9.0.0/24") };
        let id = vpn.id.clone();
        d.subnets.insert(vpn);
        let mut made = d;
        let reach = |d: &Document| d.subnets.get(id.as_str()).unwrap().may_reach.clone();
        assert!(Field::SubnetReach.complaint(&made, &id, "SERVERS, nowhere").is_some());
        assert!(Field::SubnetReach.complaint(&made, &id, "SERVERS (only DNS), internet").is_none());
        Field::SubnetReach.write(&mut made, &id, "SERVERS (only DNS), internet");
        assert_eq!(reach(&made).map(|r| r.len()), Some(2));
        assert_eq!(Field::SubnetReach.read(&made, &id).as_deref(), Some("SERVERS (DNS), internet"));
        Field::SubnetReach.write(&mut made, &id, "");
        assert_eq!(reach(&made), None);
        assert!(Field::SubnetRange.complaint(&made, &id, "").is_none(), "only its name is known");
    }
}
