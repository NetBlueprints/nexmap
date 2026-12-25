//! What part a device plays in the network diagram.

use nexmap_model::{Device, DeviceType, RackAccessory, TopologyRole};

/// Where gear made in the rack view waits until it is put on the diagram.
pub const PARKED: f64 = -9999.;

/// Whether a device is still waiting to be placed on the diagram.
pub fn is_parked(device: &Device) -> bool {
    device.is_parked()
}

/// The device's name, or its type when it has none.
pub fn display_name(device: &Device) -> &str {
    match device.name.trim() {
        "" => device.device_type.label(),
        name => name,
    }
}

/// Where a device belongs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Belongs {
    /// On the network diagram.
    Network,
    /// Only in its rack.
    Rack,
    Both,
}

impl Belongs {
    pub const ALL: [Self; 3] = [Self::Network, Self::Rack, Self::Both];

    pub fn label(self) -> &'static str {
        match self {
            Self::Network => "On the network",
            Self::Rack => "Only in the rack",
            Self::Both => "Both: network and rack",
        }
    }

    /// How a file says it.
    pub fn role(self) -> TopologyRole {
        match self {
            Self::Network => TopologyRole::Logical,
            Self::Rack => TopologyRole::PhysicalOnly,
            Self::Both => TopologyRole::Both,
        }
    }

    /// What a person said. `None` when it is worked out, as for a word we do not know.
    pub fn chosen(device: &Device) -> Option<Self> {
        Self::ALL.into_iter().find(|b| device.topology_role.as_ref() == Some(&b.role()))
    }

    /// Where a device belongs when nobody has said. Power gear without an address, panels,
    /// cable managers, blank units and shelves are only in the rack. Everything else is
    /// on the network, and in both when it is in a rack.
    pub fn usual(device: &Device) -> Self {
        let addressed = || {
            let ports = device.interfaces.iter().filter_map(|p| p.ip.as_deref());
            device.management_ip.as_deref().into_iter().chain(ports).any(|ip| !ip.trim().is_empty())
        };
        let passive = match device.device_type {
            DeviceType::PatchPanel | DeviceType::Rack => true,
            DeviceType::Ups => !addressed(),
            DeviceType::Generic => {
                is_cable_manager(device) || (device.rack_id.is_some() && device.interfaces.is_empty())
            }
            _ => is_cable_manager(device),
        };
        match (passive, device.rack_id.is_some()) {
            (true, _) => Self::Rack,
            (false, true) => Self::Both,
            (false, false) => Self::Network,
        }
    }

    pub fn of(device: &Device) -> Self {
        Self::chosen(device).unwrap_or_else(|| Self::usual(device))
    }
}

/// Whether the device is expected to have links in the network diagram.
pub fn expects_logical_links(device: &Device) -> bool {
    Belongs::of(device) != Belongs::Rack
}

/// Whether the device is a cable manager. Older files did not mark them, so
/// their stock names count too: "Cable manager 2", "cm-01".
pub fn is_cable_manager(device: &Device) -> bool {
    match &device.rack_accessory {
        Some(accessory) => *accessory == RackAccessory::CableManager,
        None => {
            let name = device.name.trim().to_lowercase();
            let is_number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
            device.device_type == DeviceType::Generic
                && device.look.is_none()
                && (name == "cable manager"
                    || name.strip_prefix("cable manager ").is_some_and(is_number)
                    || name.strip_prefix("cm").is_some_and(|n| is_number(n.strip_prefix('-').unwrap_or(n))))
        }
    }
}

/// Whether a device of this type can have a management address.
pub fn is_addressable(kind: &DeviceType) -> bool {
    use DeviceType::*;
    !matches!(
        kind,
        Isp | Cloud
            | Vpc
            | CloudSubnet
            | RouteTable
            | SecurityGroup
            | DeviceType::Rack
            | PatchPanel
            | Ups
            | MediaConverter
            | PoeInjector
            | Cdn
            | Serverless
    )
}

#[cfg(test)]
mod tests {
    use nexmap_model::Interface;

    use super::*;

    fn device(kind: DeviceType) -> Device {
        Device::new(kind, 0., 0., "l".into())
    }

    #[test]
    fn passive_rack_gear_expects_no_links() {
        let expects = |kind| expects_logical_links(&device(kind));
        for kind in
            [DeviceType::Router, DeviceType::Generic, DeviceType::Cloud, DeviceType::Other("x".into())]
        {
            assert!(expects(kind));
        }
        for kind in [DeviceType::Ups, DeviceType::PatchPanel, DeviceType::Rack] {
            assert!(!expects(kind));
        }
        let blank = Device { rack_id: Some("r".into()), ..device(DeviceType::Generic) };
        assert!(!expects_logical_links(&blank));
        assert!(expects_logical_links(&Device { interfaces: vec![Interface::new("eth0")], ..blank }));
    }

    #[test]
    fn cable_managers_are_known_by_mark_or_stock_name() {
        for name in ["cm-01", "CM2", "Cable manager", " cable manager 12 "] {
            assert!(is_cable_manager(&Device { name: name.into(), ..device(DeviceType::Generic) }), "{name}");
        }
        for name in ["cm", "cm-", "cable manager x", "cmdb-1"] {
            assert!(
                !is_cable_manager(&Device { name: name.into(), ..device(DeviceType::Generic) }),
                "{name}"
            );
        }
        let marked = Device {
            name: "cm-01".into(),
            rack_accessory: Some(RackAccessory::None),
            ..device(DeviceType::Generic)
        };
        assert!(expects_logical_links(&marked));
    }

    #[test]
    fn an_explicit_role_wins_and_an_unknown_one_is_ignored() {
        let with = |kind, role: &str| Device { topology_role: Some(role.into()), ..device(kind) };
        assert!(expects_logical_links(&with(DeviceType::Ups, "logical")));
        assert!(!expects_logical_links(&with(DeviceType::Switch, "physical-only")));
        assert!(expects_logical_links(&with(DeviceType::Switch, "both")));
        assert!(expects_logical_links(&with(DeviceType::Ups, "both")));
        assert!(!expects_logical_links(&with(DeviceType::Ups, "someday")));
        assert_eq!(Belongs::chosen(&with(DeviceType::Ups, "someday")), None);
    }

    #[test]
    fn where_a_device_belongs_is_worked_out_until_someone_says() {
        let racked = |kind| Device { rack_id: Some("r".into()), ..device(kind) };
        assert_eq!(Belongs::of(&device(DeviceType::Switch)), Belongs::Network);
        assert_eq!(Belongs::of(&racked(DeviceType::Switch)), Belongs::Both);
        assert_eq!(Belongs::of(&racked(DeviceType::Ups)), Belongs::Rack);
        let managed = Device { management_ip: Some("192.0.2.9".into()), ..racked(DeviceType::Ups) };
        assert_eq!(Belongs::of(&managed), Belongs::Both);
        let mut said = racked(DeviceType::Switch);
        for one in Belongs::ALL {
            said.topology_role = Some(one.role());
            assert_eq!(Belongs::of(&said), one);
        }
    }
}
