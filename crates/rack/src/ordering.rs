//! What gear is called on a list that somebody orders from. A design does not keep which unit of
//! the library something was, so it is known again by its shape.

use std::sync::LazyLock;

use nexmap_model::{Device, DeviceType, Id, Rack};

use crate::{
    catalogue::{GEAR, Gear},
    gear::{has_slot, is_cable_manager, is_power_port, kind_label, plural, span_of},
    mounting,
    placement::{Fixing, Slot},
};

/// The library with how many ports each unit has once it is made.
static MADE: LazyLock<Vec<(&'static Gear, Device, usize)>> = LazyLock::new(|| {
    let made = |gear: &'static Gear| {
        let unit = gear.device("", Id::from("l"));
        let ports = ports_of(&unit);
        (gear, unit, ports)
    };
    GEAR.iter().map(made).collect()
});

/// The ports it is sold by. The inlets of its power supplies are none of them, but the outlets
/// of a strip are.
fn ports_of(device: &Device) -> usize {
    let all = device.count_ports(|_| false).1;
    let power = device.interfaces.iter().filter(|p| is_power_port(device, p)).count();
    if power < all { all - power } else { all }
}

/// The unit of the library that this is, when there is just one of its shape.
fn in_library(device: &Device) -> Option<&'static Gear> {
    if !has_slot(device) && device.mount.is_none() {
        return None;
    }
    let (ports, manager) = (ports_of(device), is_cable_manager(device));
    let is_like = |(gear, made, own): &&(&Gear, Device, usize)| {
        made.device_type == device.device_type
            && *own == ports
            && made.look_word() == device.look_word()
            && gear.cable_manager == manager
            && gear.rail == (Slot::of(device).fixing == Fixing::Rail)
            && (gear.full_height || gear.span == span_of(device))
    };
    let mut found = MADE.iter().filter(is_like).map(|(gear, ..)| *gear);
    // Two of one shape, such as a short server and a long one, are told apart by their depth.
    let first = found.next()?;
    let rest: Vec<&Gear> = found.collect();
    if rest.is_empty() {
        return Some(first);
    }
    let mut deep = std::iter::once(first).chain(rest).filter(|gear| gear.depth_mm == device.depth_mm);
    deep.next().filter(|_| deep.next().is_none())
}

/// "12U wall cabinet, 400 mm deep"
pub fn rack_name(rack: &Rack) -> String {
    let mut kind = mounting::describe(rack).to_owned();
    if let Some(first) = kind.get_mut(..1) {
        first.make_ascii_lowercase();
    }
    let depth = rack.depth_mm.filter(|d| d.is_finite() && *d > 0.);
    let deep = depth.map_or(String::new(), |d| format!(", {} deep", mounting::millimetres(d)));
    format!("{}U {kind}{deep}", rack.ru_height)
}

/// "Switch", "Cable manager", or what somebody called it where its kind says nothing.
pub fn kind(device: &Device) -> String {
    let is_plain = matches!(device.device_type, DeviceType::Generic | DeviceType::Other(_));
    if is_cable_manager(device) {
        return "Cable manager".into();
    }
    match device.known_look() {
        Some(look) if is_plain && !matches!(look.key, "rack" | "wall") => return look.label.into(),
        Some(look) if matches!(look.key, "battery" | "rectifier" | "breakers") => return look.label.into(),
        _ if !is_plain => return kind_label(device).into(),
        _ => {}
    }
    // "Outlet 07" and "Outlet 08" are two of one thing.
    let name = device.name.trim().trim_end_matches(|c: char| c.is_ascii_digit());
    let name = name.trim_end_matches([' ', '-', '_', '#']);
    if name.is_empty() { "Device".into() } else { name.chars().take(60).collect() }
}

/// As much as is known of what to order, for gear without a make and a model: its name in the
/// library, such as "48-port PoE switch, 4 uplinks", or else "Switch, 24 ports, 1U".
pub fn name(device: &Device) -> String {
    let is_racked = has_slot(device) && Slot::of(device).fixing == Fixing::Rack;
    if let Some(gear) = in_library(device) {
        // Blanks and cable managers are sold by their height, and only the taller ones say it.
        let is_part = gear.device_type == &DeviceType::Generic && !gear.rail && !gear.label.contains("U)");
        return if is_part { format!("{} ({}U)", gear.label, gear.span) } else { gear.label.into() };
    }
    let mut out = kind(device);
    let ports = ports_of(device);
    if ports > 1 {
        out += &format!(", {}", plural(ports, "port"));
    }
    if is_racked {
        out += &format!(", {}U", span_of(device));
    }
    out
}

/// Whether it is a thing that somebody can have in hand. The provider and what runs in a cloud or
/// on a machine are on the diagram too.
pub fn is_a_part(device: &Device) -> bool {
    use DeviceType::*;
    let is_abstract = matches!(
        device.device_type,
        Isp | InternetGateway
            | NatGateway
            | Vm
            | Container
            | Kubernetes
            | WebApp
            | ApiGateway
            | Serverless
            | Queue
            | MessageBroker
            | Cache
            | Dns
            | Identity
            | SecretStore
            | Monitoring
            | MailServer
            | ManagedDb
            | ObjectStorage
            | Repository
            | Proxy
            | Cloud
            | Vpc
            | CloudSubnet
            | RouteTable
            | SecurityGroup
            | Cdn
            | DeviceType::Rack
    );
    // An appliance for one of these stands in a rack or has a model.
    let is_solid = device.ru.is_some() || device.model.as_deref().is_some_and(|m| !m.trim().is_empty());
    !is_abstract || is_solid && device.device_type != Isp
}
