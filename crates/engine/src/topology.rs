//! What part a device plays in the network diagram.

use nexmap_model::{Device, DeviceType, RackAccessory, TopologyRole};

/// Where gear made in the rack view waits until it is put on the diagram.
pub const PARKED: f64 = -9999.;

/// Whether a device is still waiting to be placed on the diagram.
pub fn is_parked(device: &Device) -> bool {
    device.x <= -9000. && device.y <= -9000.
}

/// The device's name, or its type when it has none.
pub fn display_name(device: &Device) -> &str {
    match device.name.trim() {
        "" => device.device_type.label(),
        name => name,
    }
}

/// Whether the device is expected to have links in the network diagram. Power
/// gear, panels, cable managers and blank rack units are not, unless the device
/// says otherwise.
pub fn expects_logical_links(device: &Device) -> bool {
    match (&device.topology_role, &device.device_type) {
        (Some(TopologyRole::Logical), _) => true,
        (Some(TopologyRole::PhysicalOnly), _) => false,
        (_, DeviceType::Ups | DeviceType::PatchPanel | DeviceType::Rack) => false,
        _ if is_cable_manager(device) => false,
        (_, DeviceType::Generic) => device.rack_id.is_none() || !device.interfaces.is_empty(),
        _ => true,
    }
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
        assert!(!expects_logical_links(&with(DeviceType::Ups, "both")));
    }
}
