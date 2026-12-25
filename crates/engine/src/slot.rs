//! Where a device sits in a rack, and which devices cannot share a space.

use nexmap_model::{Bay, Device, DeviceType, Face, Mount};

/// The space a device takes in its rack. Values a newer version may have added
/// read as the default: rack-mounted, front, full width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    /// Lowest unit taken, counting from 1 at the bottom.
    pub bottom: i64,
    /// Highest unit taken.
    pub top: i64,
    /// In a side channel, beside the units rather than in them.
    pub rail: bool,
    pub rear: bool,
    pub width: Width,
    /// Fills the rack front to back, so it blocks the other face too. Panels and
    /// blanks are shallow.
    pub deep: bool,
    pub depth_mm: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    Full,
    Left,
    Right,
}

impl Slot {
    /// `None` for a device without a rack position.
    pub fn of(device: &Device) -> Option<Self> {
        let bottom = i64::from(device.ru?);
        Some(Self {
            bottom,
            top: bottom + i64::from(device.ru_span.unwrap_or(1).max(1)) - 1,
            rail: device.mount == Some(Mount::Rail),
            rear: device.side == Some(Face::Rear),
            width: match device.bay {
                Some(Bay::Left) => Width::Left,
                Some(Bay::Right) => Width::Right,
                _ => Width::Full,
            },
            deep: is_full_depth(&device.device_type),
            depth_mm: device.depth_mm.filter(|depth| *depth > 0.),
        })
    }

    pub fn shares_units(&self, other: &Self) -> bool {
        self.bottom <= other.top && other.bottom <= self.top
    }

    /// Whether two devices in one rack physically need the same space.
    pub fn collides(&self, other: &Self, rack_depth_mm: Option<f64>) -> bool {
        if self.rail != other.rail || !self.shares_units(other) {
            return false;
        }
        if self.rail {
            // Each face has a left and a right channel. Older files say "full"
            // for the right one.
            let left = |slot: &Self| slot.width == Width::Left;
            return self.rear == other.rear && left(self) == left(other);
        }
        if self.rear != other.rear {
            let known = self.depths(other).zip(rack_depth_mm.filter(|depth| *depth > 0.));
            return self.deep && other.deep && known.is_none_or(|(needed, depth)| needed > depth);
        }
        self.width == Width::Full || other.width == Width::Full || self.width == other.width
    }

    /// The depth both need back to back, when both record one.
    pub fn depths(&self, other: &Self) -> Option<f64> {
        Some(self.depth_mm? + other.depth_mm?)
    }
}

/// Whether a chassis of this type normally fills the rack front to back.
pub fn is_full_depth(kind: &DeviceType) -> bool {
    use DeviceType::*;
    matches!(
        kind,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(kind: DeviceType, ru: i32, edit: impl FnOnce(&mut Device)) -> Slot {
        let mut device = Device { ru: Some(ru), ..Device::new(kind, 0., 0., "l".into()) };
        edit(&mut device);
        Slot::of(&device).unwrap()
    }

    #[test]
    fn half_width_devices_share_a_unit_but_full_ones_do_not() {
        let at = |bay| slot(DeviceType::Switch, 1, |d| d.bay = Some(bay));
        assert!(!at(Bay::Left).collides(&at(Bay::Right), None));
        assert!(at(Bay::Left).collides(&at(Bay::Left), None));
        assert!(at(Bay::Left).collides(&at(Bay::Full), None));
        assert!(!at(Bay::Full).collides(&slot(DeviceType::Switch, 2, |_| {}), None));
    }

    #[test]
    fn deep_devices_back_to_back_are_judged_by_real_depth_when_known() {
        let deep =
            |mm: Option<f64>, face| slot(DeviceType::Switch, 1, |d| (d.depth_mm, d.side) = (mm, Some(face)));
        assert!(deep(None, Face::Front).collides(&deep(None, Face::Rear), Some(1000.)));
        assert!(!deep(Some(300.), Face::Front).collides(&deep(Some(300.), Face::Rear), Some(1000.)));
        assert!(deep(Some(600.), Face::Front).collides(&deep(Some(600.), Face::Rear), Some(1000.)));
        let panel = slot(DeviceType::PatchPanel, 1, |_| {});
        assert!(!panel.collides(&deep(None, Face::Rear), None));
    }

    #[test]
    fn rail_items_only_meet_in_the_same_channel() {
        let rail = |bay, face| {
            slot(DeviceType::Ups, 1, |d| {
                (d.mount, d.bay, d.side) = (Some(Mount::Rail), Some(bay), Some(face))
            })
        };
        assert!(rail(Bay::Full, Face::Rear).collides(&rail(Bay::Right, Face::Rear), None));
        assert!(!rail(Bay::Left, Face::Rear).collides(&rail(Bay::Right, Face::Rear), None));
        assert!(!rail(Bay::Left, Face::Rear).collides(&rail(Bay::Left, Face::Front), None));
        assert!(!rail(Bay::Left, Face::Front).collides(&slot(DeviceType::Switch, 1, |_| {}), None));
    }
}
