//! What a device is, physically: the rules every other module agrees on.

use nexmap_engine::{fit::connector, topology::expects_logical_links};
use nexmap_model::{
    Bay, Device, DeviceType, Document, Face, Id, Interface, Layer, Mount, PowerFeed, RackAccessory,
};

/// Where rack gear waits, far off the network diagram, until it is drawn there.
pub const PARKED: f64 = -9999.;

/// The most a single figure from a file may add to a total. Keeps sums finite.
const MAX_FIGURE: f64 = 1e9;

/// One of a rack's two power feeds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Feed {
    A,
    B,
}

impl Feed {
    pub const BOTH: [Self; 2] = [Self::A, Self::B];

    pub fn other(self) -> Self {
        match self {
            Self::A => Self::B,
            Self::B => Self::A,
        }
    }
}

impl std::fmt::Display for Feed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if *self == Self::A { "A" } else { "B" })
    }
}

impl From<Feed> for PowerFeed {
    fn from(feed: Feed) -> Self {
        match feed {
            Feed::A => Self::A,
            Feed::B => Self::B,
        }
    }
}

/// A face of a rack, or of a unit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Side {
    #[default]
    Front,
    Rear,
}

impl Side {
    pub fn opposite(self) -> Self {
        match self {
            Self::Front => Self::Rear,
            Self::Rear => Self::Front,
        }
    }

    /// Absent means front.
    pub fn of(face: Option<&Face>) -> Self {
        if face == Some(&Face::Rear) { Self::Rear } else { Self::Front }
    }
}

impl std::fmt::Display for Side {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if *self == Self::Front { "front" } else { "rear" })
    }
}

impl From<Side> for Face {
    fn from(side: Side) -> Self {
        match side {
            Side::Front => Self::Front,
            Side::Rear => Self::Rear,
        }
    }
}

/// How much of the rack's width a unit takes. On a rail it names the channel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Width {
    #[default]
    Full,
    Left,
    Right,
}

impl Width {
    /// Absent means full.
    pub fn of(bay: Option<&Bay>) -> Self {
        match bay {
            Some(Bay::Left) => Self::Left,
            Some(Bay::Right) => Self::Right,
            _ => Self::Full,
        }
    }
}

impl std::fmt::Display for Width {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Full => "full",
            Self::Left => "left",
            Self::Right => "right",
        })
    }
}

impl From<Width> for Bay {
    fn from(width: Width) -> Self {
        match width {
            Width::Full => Self::Full,
            Width::Left => Self::Left,
            Width::Right => Self::Right,
        }
    }
}

/// A figure from a file, made safe to add up.
pub(crate) fn figure(value: Option<f64>) -> f64 {
    value.filter(|v| v.is_finite()).unwrap_or(0.).clamp(0., MAX_FIGURE)
}

/// A figure that only counts when it is above zero.
pub(crate) fn positive(value: Option<f64>) -> Option<f64> {
    Some(figure(value)).filter(|v| *v > 0.)
}

/// Height in rack units, at least 1 and within what a rack can hold.
pub(crate) fn span_of(device: &Device) -> i32 {
    device.ru_span.unwrap_or(1).max(1)
}

pub(crate) fn plural(count: usize, one: &str) -> String {
    format!("{count} {one}{}", if count == 1 { "" } else { "s" })
}

/// Whether `text` holds `word` standing on its own, ignoring case.
pub(crate) fn has_word(text: &str, word: &str) -> bool {
    text.split(|c: char| !c.is_alphanumeric()).any(|w| w.eq_ignore_ascii_case(word))
}

fn is_mounted_on_rail(device: &Device) -> bool {
    device.mount == Some(Mount::Rail)
}

/// Whether the device has a rack and a unit. The rack itself may no longer exist.
pub fn has_slot(device: &Device) -> bool {
    device.rack_id.is_some() && device.ru.is_some()
}

/// Whether gear of this type fills a unit from front to rear. Patch panels,
/// blanks and other thin parts do not, so they can sit back to back.
pub fn is_full_depth(device_type: &DeviceType) -> bool {
    use DeviceType::*;
    matches!(
        device_type,
        Switch
            | Router
            | LoadBalancer
            | AccessPoint
            | WirelessController
            | Modem
            | Server
            | Storage
            | Nas
            | Vm
            | Container
            | Firewall
            | Ups
            | SdwanEdge
            | CellularRouter
            | MediaConverter
            | PoeInjector
            | NetworkTap
            | KvmSwitch
            | TimeServer
            | PhoneSystem
            | Dslam
            | Olt
            | OpticalMux
            | IntrusionDetection
            | AccessControl
            | WebFirewall
            | VideoRecorder
            | MediaPlayer
    )
}

/// A cable manager, marked as one or, in older files, known by its stock name.
pub fn is_cable_manager(device: &Device) -> bool {
    if let Some(accessory) = &device.rack_accessory {
        return *accessory == RackAccessory::CableManager;
    }
    if device.device_type != DeviceType::Generic || device.look.is_some() {
        return false;
    }
    let name = device.name.trim().to_ascii_lowercase();
    let numbered = |rest: &str| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit());
    match name.strip_prefix("cable manager") {
        Some(rest) => rest.is_empty() || rest.strip_prefix(' ').is_some_and(numbered),
        None => name.strip_prefix("cm").is_some_and(|rest| numbered(rest.strip_prefix('-').unwrap_or(rest))),
    }
}

/// A power strip: on the side rail, which files store as a rail-mounted UPS, or
/// lying across the rack, which its look says.
pub fn is_pdu(device: &Device) -> bool {
    device.device_type == DeviceType::Ups
        && (is_mounted_on_rail(device) || matches!(device.look.as_deref(), Some("strip" | "transfer")))
}

/// A transfer switch: it has two inputs, one on each feed, and keeps what is in it on from
/// whichever is there. Files from before may name one feed for it, which says nothing.
pub fn is_transfer_switch(device: &Device) -> bool {
    is_pdu(device) && device.look.as_deref() == Some("transfer")
}

/// What a device is called by its kind. Files keep a power strip and a transfer switch as a UPS,
/// which they are not, and a card terminal or a kiosk as a till.
pub fn kind_label(device: &Device) -> &str {
    match device {
        d if is_transfer_switch(d) => "Transfer switch",
        d if is_pdu(d) => "Power strip",
        d => match d.known_look() {
            Some(look) if d.device_type == DeviceType::PointOfSale => look.label,
            _ => d.device_type.label(),
        },
    }
}

/// A shelf that powers its own chassis, or the batteries and breakers beside one.
/// Files store it as a UPS too, so it is known by its look or its name.
pub(crate) fn is_power_shelf(device: &Device) -> bool {
    device.device_type == DeviceType::Ups
        && (matches!(device.look.as_deref(), Some("rectifier" | "breakers" | "battery"))
            || has_word(&device.name, "psu")
            || device.name.to_ascii_lowercase().contains("power shelf"))
}

/// A UPS in the rack, which backs a feed instead of plugging into it.
pub fn is_rack_ups(device: &Device) -> bool {
    device.device_type == DeviceType::Ups && !is_pdu(device) && !is_power_shelf(device)
}

/// Whether it is said which feed a UPS in the rack carries. Until then nothing counts as being
/// on it, neither here nor on the sheet.
pub fn carries_a_feed(device: &Device) -> bool {
    is_rack_ups(device) && device.power_feed.is_some()
}

/// Whether the unit has a cord to plug into a strip. Passive gear with a power draw or a
/// supply of its own has one too: nothing draws power without a cord.
pub fn needs_power_cord(device: &Device) -> bool {
    !is_mounted_on_rail(device)
        && device.device_type != DeviceType::Ups
        && !is_cable_manager(device)
        && (is_full_depth(&device.device_type)
            || positive(device.watts).is_some()
            || !crate::parts::supplies_of(device).is_empty())
}

/// The feeds a unit's cords go to: those of its supplies, where it says what they are.
/// Absent means A only.
pub fn feeds_of(device: &Device) -> &'static [Feed] {
    if !device.parts.is_empty() {
        let supplies = crate::parts::supplies_of(device);
        let on = |feed| supplies.iter().any(|s| s.feed == feed);
        match (on(Feed::A), on(Feed::B)) {
            (true, true) => return &Feed::BOTH,
            (true, false) => return &[Feed::A],
            (false, true) => return &[Feed::B],
            (false, false) => {}
        }
    }
    match device.power_feed {
        Some(PowerFeed::Both) => &Feed::BOTH,
        Some(PowerFeed::B) => &[Feed::B],
        _ => &[Feed::A],
    }
}

/// The one feed a strip or UPS is on.
pub fn feed_of_source(device: &Device) -> Feed {
    if device.power_feed == Some(PowerFeed::B) { Feed::B } else { Feed::A }
}

/// Whether a port is a power outlet or inlet: see [`nexmap_engine::fit`].
pub fn is_power_port(device: &Device, port: &Interface) -> bool {
    connector(device, port).is_power()
}

/// Whether a cable run carries on through the device. Only patch panels do that, and the wall
/// outlets of a later version.
pub fn passes_through(device_type: &DeviceType) -> bool {
    *device_type == DeviceType::PatchPanel || device_type.is_wall_outlet()
}

/// Whether the device belongs in the network diagram, not only in a rack.
pub fn belongs_on_diagram(device: &Device) -> bool {
    expects_logical_links(device)
}

/// Whether the device has no place on the network diagram yet.
pub fn is_parked(device: &Device) -> bool {
    device.is_parked()
}

/// The layer new gear goes on, made if the document has none.
pub(crate) fn home_layer(document: &mut Document) -> Id {
    if let Some(layer) = document.layers.iter().next() {
        return layer.id.clone();
    }
    let layer = Layer::new("Default", 0.);
    let id = layer.id.clone();
    document.layers.insert(layer);
    id
}

/// Hands out names nobody has: "PDU", "PDU 2", "PDU 3".
pub(crate) struct Names {
    taken: std::collections::HashSet<String>,
    next: std::collections::HashMap<String, usize>,
}

impl Names {
    /// Knows the names of a document's racks instead of its devices.
    pub fn of_racks(document: &Document) -> Self {
        Self { taken: document.racks.iter().map(|r| r.name.clone()).collect(), next: Default::default() }
    }

    pub fn of(document: &Document) -> Self {
        Self { taken: document.devices.iter().map(|d| d.name.clone()).collect(), next: Default::default() }
    }

    /// Knows these names.
    pub fn among(taken: impl IntoIterator<Item = String>) -> Self {
        Self { taken: taken.into_iter().collect(), next: Default::default() }
    }

    /// The name itself while it is free, otherwise the next one.
    pub fn free(&mut self, name: &str) -> String {
        if self.taken.insert(name.to_owned()) { name.to_owned() } else { self.copy_of(name) }
    }

    pub fn claim(&mut self, base: &str) -> String {
        let mut name = base.to_owned();
        let next = self.next.entry(base.to_owned()).or_insert(2);
        while !self.taken.insert(name.clone()) {
            name = format!("{base} {next}");
            *next += 1;
        }
        name
    }

    /// A free name for a copy: "sw-01" gives "sw-02". A name that does not end in
    /// a number gets one.
    pub fn copy_of(&mut self, name: &str) -> String {
        let digits = name.chars().rev().take_while(char::is_ascii_digit).count();
        let (head, tail) = name.split_at(name.len() - digits);
        let Ok(number) = tail.parse::<u32>() else { return self.claim(name) };
        let mut next = u64::from(number) + 1;
        loop {
            let name = format!("{head}{next:0digits$}");
            if self.taken.insert(name.clone()) {
                return name;
            }
            next += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::*;

    #[test]
    fn a_cable_manager_is_known_by_its_mark_or_its_stock_name() {
        let named = |name: &str| Device { name: name.into(), ..device("g", DeviceType::Generic) };
        for name in ["cm-01", "CM2", "Cable manager", "cable manager 2"] {
            assert!(is_cable_manager(&named(name)), "{name}");
        }
        for name in ["Blank", "cm", "cm-", "Cable manager x", "cable managers"] {
            assert!(!is_cable_manager(&named(name)), "{name}");
        }
        assert!(!is_cable_manager(&Device { rack_accessory: Some(RackAccessory::None), ..named("cm-01") }));
        assert!(!is_cable_manager(&Device { name: "cm-01".into(), ..device("s", DeviceType::Switch) }));
    }

    #[test]
    fn only_a_rail_mounted_ups_is_a_strip() {
        let ups = device("u", DeviceType::Ups);
        assert!(is_rack_ups(&ups) && !is_pdu(&ups) && !needs_power_cord(&ups));
        let strip = Device { mount: Some(Mount::Rail), ..ups.clone() };
        assert!(is_pdu(&strip) && !is_rack_ups(&strip));
        assert!(!is_rack_ups(&Device { name: "PSU shelf 2".into(), ..ups }));
    }

    #[test]
    fn the_recorded_connector_decides_whether_a_port_is_power() {
        let ups = device("u", DeviceType::Ups);
        let port = |kind: Option<&str>| Interface { kind: kind.map(Into::into), ..port("p") };
        assert!(is_power_port(&ups, &port(None)));
        assert!(!is_power_port(&ups, &port(Some("RJ45"))));
        let server = device("s", DeviceType::Server);
        assert!(is_power_port(&server, &port(Some("IEC C14"))));
        assert!(!is_power_port(&server, &port(None)));
    }

    #[test]
    fn figures_from_a_file_cannot_poison_a_total() {
        assert_eq!(figure(Some(f64::NAN)), 0.);
        assert_eq!(figure(Some(f64::INFINITY)), 0.);
        assert_eq!(figure(Some(-5.)), 0.);
        assert_eq!(figure(Some(1e300)), 1e9);
    }

    #[test]
    fn power_gear_and_passive_parts_stay_off_the_diagram() {
        assert!(belongs_on_diagram(&device("s", DeviceType::Switch)));
        assert!(!belongs_on_diagram(&device("p", DeviceType::PatchPanel)));
        let shelf = racked("x", DeviceType::Generic, 1, 1);
        assert!(!belongs_on_diagram(&shelf));
        assert!(belongs_on_diagram(&Device {
            topology_role: Some(nexmap_model::TopologyRole::Logical),
            ..shelf
        }));
    }
}
