//! The gear library and the kinds of rack to put it in.
//!
//! Sizes, weights and power draws are typical of each class of equipment, taken
//! from published data sheets. Depth runs from the front face to the rearmost
//! fixed part, with power supplies and without the bezel or cable brackets.

use nexmap_model::{Device, DeviceType, Id, Interface, Mount, PostType, Rack, RackAccessory};

use crate::{
    gear::{PARKED, Side, Width, is_full_depth},
    placement::{Fixing, Slot},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Switches,
    Network,
    Compute,
    PowerAndCable,
    Fittings,
}

impl Group {
    pub const ALL: [Self; 5] =
        [Self::Switches, Self::Network, Self::Compute, Self::PowerAndCable, Self::Fittings];

    pub fn label(self) -> &'static str {
        match self {
            Self::Switches => "Switches",
            Self::Network => "Network",
            Self::Compute => "Compute",
            Self::PowerAndCable => "Power and cable",
            Self::Fittings => "Other",
        }
    }
}

/// One kind of gear in the library.
#[derive(Clone, Copy, Debug)]
pub struct Gear {
    pub key: &'static str,
    pub label: &'static str,
    pub device_type: &'static DeviceType,
    pub group: Group,
    /// Height in rack units. Nominal when `full_height` is set.
    pub span: i32,
    /// Runs the full height of its rack, on the side rail.
    pub full_height: bool,
    pub rail: bool,
    pub ports: usize,
    /// The first port's name. Later ones count up from the number it ends in.
    first_port: (&'static str, usize),
    /// Typical draw. Power sources and passive parts have none.
    pub watts: f64,
    pub weight_kg: f64,
    /// `None` for parts so thin that their depth never matters.
    pub depth_mm: Option<f64>,
    /// What a UPS can supply.
    pub output_watts: Option<f64>,
    pub cable_manager: bool,
    /// The name a new one gets, where the type's own name would mislead.
    name: Option<&'static str>,
}

impl Gear {
    /// What a new unit is called before it is numbered.
    pub fn base_name(&self) -> &str {
        self.name.unwrap_or(self.device_type.label())
    }

    /// Its height in a rack of `rack_height` units.
    pub fn span_in(&self, rack_height: i32) -> i32 {
        if self.full_height { rack_height.max(1) } else { self.span }
    }

    /// A slot of its shape. Rail gear goes on the rear, where the power is, and
    /// vertical managers on the front, where the patch cords are.
    pub fn slot(&self, ru: i32, span: i32) -> Slot {
        Slot {
            fixing: if self.rail { Fixing::Rail } else { Fixing::Rack },
            side: if self.rail && !self.cable_manager { Side::Rear } else { Side::Front },
            width: if self.rail { Width::Right } else { Width::Full },
            full_depth: is_full_depth(self.device_type),
            depth_mm: self.depth_mm,
            ..Slot::new(ru, span)
        }
    }

    pub fn port_name(&self, index: usize) -> String {
        format!("{}{}", self.first_port.0, self.first_port.1 + index)
    }

    /// A new unit, not yet in a rack or on the network diagram.
    pub fn device(&self, name: impl Into<String>, layer: Id) -> Device {
        let outlet = (*self.device_type == DeviceType::Ups).then(|| "C13".to_owned());
        let some = |value: f64| (value > 0.).then_some(value);
        Device {
            name: name.into(),
            ru_span: Some(self.span),
            mount: Some(if self.rail { Mount::Rail } else { Mount::Rack }),
            watts: some(self.watts),
            weight_kg: some(self.weight_kg),
            depth_mm: self.depth_mm,
            rated_watts: self.output_watts,
            rack_accessory: self.cable_manager.then_some(RackAccessory::CableManager),
            interfaces: (0..self.ports)
                .map(|i| Interface { kind: outlet.clone(), ..Interface::new(self.port_name(i)) })
                .collect(),
            ..Device::new(self.device_type.clone(), PARKED, PARKED, layer)
        }
    }

    /// "1U · 48 ports · 120 W · 5 kg · 380 mm deep"
    pub fn summary(&self) -> String {
        let mut parts = vec![match (self.full_height, self.rail) {
            (true, _) => "Full height, 0U".into(),
            (_, true) => format!("0U, {} units high", self.span),
            _ => format!("{}U", self.span),
        }];
        if self.ports > 0 {
            parts.push(crate::gear::plural(self.ports, "port"));
        }
        if self.watts > 0. {
            parts.push(format!("{} W", self.watts));
        }
        if let Some(watts) = self.output_watts {
            parts.push(format!("{watts} W output"));
        }
        if self.weight_kg > 0. {
            parts.push(format!("{} kg", self.weight_kg));
        }
        if let Some(depth) = self.depth_mm {
            parts.push(format!("{depth} mm deep"));
        }
        parts.join(" · ")
    }
}

const PART: Gear = Gear {
    key: "",
    label: "",
    device_type: &DeviceType::Generic,
    group: Group::Fittings,
    span: 1,
    full_height: false,
    rail: false,
    ports: 0,
    first_port: ("eth", 0),
    watts: 0.,
    weight_kg: 0.,
    depth_mm: None,
    output_watts: None,
    cable_manager: false,
    name: None,
};

struct Ports(usize, &'static str, usize);
const NONE: Ports = Ports(0, "eth", 0);
const fn gigabit(count: usize) -> Ports {
    Ports(count, "Gi1/0/", 1)
}

const fn unit(
    key: &'static str,
    label: &'static str,
    device_type: &'static DeviceType,
    group: Group,
    span: i32,
    ports: Ports,
    (watts, weight_kg, depth_mm): (f64, f64, f64),
) -> Gear {
    Gear {
        key,
        label,
        device_type,
        group,
        span,
        ports: ports.0,
        first_port: (ports.1, ports.2),
        watts,
        weight_kg,
        depth_mm: Some(depth_mm),
        ..PART
    }
}

/// Everything in the library, in display order.
pub static GEAR: [Gear; 37] = {
    use DeviceType::*;
    use Group::*;
    [
        unit("sw-48", "48-port switch", &Switch, Switches, 1, gigabit(48), (120., 5., 380.)),
        unit("sw-24", "24-port switch", &Switch, Switches, 1, gigabit(24), (60., 4., 290.)),
        unit("sw-16", "16-port switch", &Switch, Switches, 1, gigabit(16), (30., 3., 230.)),
        unit("sw-8", "8-port switch", &Switch, Switches, 1, gigabit(8), (15., 2., 180.)),
        unit("sw-4", "4-port switch", &Switch, Switches, 1, gigabit(4), (10., 1.5, 150.)),
        unit("sw-core", "Core switch (10G)", &Switch, Switches, 2, Ports(24, "Te1/", 1), (350., 9., 540.)),
        Gear {
            name: Some("Spine"),
            ..unit(
                "sw-spine",
                "Spine switch (32× 100G)",
                &Switch,
                Switches,
                1,
                Ports(32, "Hu1/0/", 1),
                (350., 9., 560.),
            )
        },
        unit("router", "Router", &Router, Network, 1, gigabit(8), (80., 4., 280.)),
        unit("firewall", "Firewall", &Firewall, Network, 1, Ports(6, "eth", 0), (60., 4., 260.)),
        unit("lb", "Load balancer", &LoadBalancer, Network, 1, Ports(4, "Te1/", 1), (100., 5., 550.)),
        unit("wlc", "WLAN controller", &WirelessController, Network, 1, gigabit(4), (60., 4., 230.)),
        Gear {
            name: Some("Console"),
            ..unit("console", "Console server", &Switch, Network, 1, Ports(16, "tty", 1), (25., 3., 220.))
        },
        unit("server-2u", "Server (2U)", &Server, Compute, 2, Ports(2, "nic", 0), (400., 24., 750.)),
        unit("server-1u", "Server (1U)", &Server, Compute, 1, Ports(2, "nic", 0), (250., 16., 740.)),
        Gear {
            name: Some("Server"),
            ..unit(
                "server-short",
                "Short server (1U)",
                &Server,
                Compute,
                1,
                Ports(2, "nic", 0),
                (60., 5., 250.),
            )
        },
        Gear {
            name: Some("Blade chassis"),
            ..unit(
                "blade",
                "Blade chassis (6U)",
                &Server,
                Compute,
                6,
                Ports(0, "nic", 0),
                (2500., 110., 820.),
            )
        },
        Gear {
            name: Some("GPU server"),
            ..unit("gpu-4u", "GPU server (4U)", &Server, Compute, 4, Ports(4, "nic", 0), (2000., 45., 850.))
        },
        unit("storage", "Storage (4U)", &Storage, Compute, 4, Ports(2, "nic", 0), (300., 38., 700.)),
        unit("nas-1u", "NAS (1U, 4-bay)", &Nas, Compute, 1, Ports(2, "nic", 0), (80., 8., 330.)),
        Gear {
            name: Some("Tape library"),
            ..unit("tape", "Tape library (2U)", &Storage, Compute, 2, Ports(1, "eth", 0), (80., 18., 750.))
        },
        Gear { depth_mm: None, ..unit("pc", "PC", &EndUser, Compute, 1, Ports(1, "eth", 0), (200., 8., 0.)) },
        Gear {
            output_watts: Some(3000.),
            ..unit("ups", "UPS (2U, 3 kVA)", &Ups, PowerAndCable, 2, NONE, (0., 30., 650.))
        },
        Gear {
            output_watts: Some(600.),
            ..unit("ups-1u", "UPS (1U, 1 kVA)", &Ups, PowerAndCable, 1, NONE, (0., 13., 245.))
        },
        Gear {
            output_watts: Some(10_000.),
            ..unit("ups-6u", "UPS (6U, 10 kVA)", &Ups, PowerAndCable, 6, NONE, (0., 110., 710.))
        },
        Gear {
            name: Some("PSU shelf"),
            ..unit("psu", "PSU shelf", &Ups, PowerAndCable, 2, NONE, (0., 15., 420.))
        },
        Gear {
            rail: true,
            depth_mm: None,
            name: Some("PDU"),
            ..unit("pdu", "PDU (0U rail)", &Ups, PowerAndCable, 6, Ports(8, "C13-", 1), (0., 1.5, 0.))
        },
        Gear {
            rail: true,
            full_height: true,
            depth_mm: None,
            name: Some("PDU"),
            ..unit(
                "pdu-full",
                "PDU, full height (0U)",
                &Ups,
                PowerAndCable,
                42,
                Ports(24, "C13-", 1),
                (0., 6., 0.),
            )
        },
        Gear {
            cable_manager: true,
            depth_mm: None,
            name: Some("Cable manager"),
            ..unit("cable-mgr", "Cable manager", &Generic, PowerAndCable, 1, NONE, (0., 1., 0.))
        },
        Gear {
            cable_manager: true,
            rail: true,
            full_height: true,
            depth_mm: None,
            name: Some("Vertical manager"),
            ..unit("vcm", "Vertical cable manager (0U)", &Generic, PowerAndCable, 42, NONE, (0., 9., 0.))
        },
        unit("patch-24", "Patch panel (24)", &PatchPanel, Fittings, 1, Ports(24, "", 1), (0., 1.5, 30.)),
        unit("patch-48", "Patch panel (48)", &PatchPanel, Fittings, 1, Ports(48, "", 1), (0., 2.5, 110.)),
        Gear {
            name: Some("Fibre panel"),
            ..unit(
                "fibre",
                "Fibre panel (24 LC)",
                &PatchPanel,
                Fittings,
                1,
                Ports(24, "LC", 1),
                (0., 2.5, 230.),
            )
        },
        Gear {
            name: Some("Fibre enclosure"),
            ..unit(
                "fibre-48",
                "Fibre enclosure (48 LC)",
                &PatchPanel,
                Fittings,
                1,
                Ports(48, "LC", 1),
                (0., 3.5, 280.),
            )
        },
        Gear {
            name: Some("KVM console"),
            ..unit("kvm", "KVM console drawer", &EndUser, Fittings, 1, Ports(1, "eth", 0), (30., 15., 600.))
        },
        Gear {
            depth_mm: None,
            name: Some("Blank"),
            ..unit("blank", "Blanking panel", &Generic, Fittings, 1, NONE, (0., 0.3, 0.))
        },
        Gear {
            depth_mm: None,
            name: Some("Brush panel"),
            ..unit("brush", "Brush panel", &Generic, Fittings, 1, NONE, (0., 0.4, 0.))
        },
        Gear {
            name: Some("Shelf"),
            ..unit("shelf", "Shelf (2U)", &Generic, Fittings, 2, NONE, (0., 3., 400.))
        },
    ]
};

/// Finds gear by its key.
pub fn gear(key: &str) -> Option<&'static Gear> {
    GEAR.iter().find(|g| g.key == key)
}

/// A kind of rack to start from.
#[derive(Debug)]
pub struct RackKind {
    pub key: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub height: i32,
    pub posts: PostType,
    pub width_in: f64,
    /// Usable mounting depth. An open two-post rack has no limit.
    pub depth_mm: Option<f64>,
}

impl RackKind {
    /// Sets a rack to this kind, keeping its name, gear and place in the row.
    pub fn apply(&self, rack: &mut Rack) {
        rack.ru_height = self.height;
        rack.post_type = Some(self.posts.clone());
        rack.width_in = Some(self.width_in);
        rack.preset_id = Some(self.key.to_owned());
        rack.depth_mm = self.depth_mm;
    }

    pub fn rack(&self, name: impl Into<String>) -> Rack {
        let mut rack = Rack::new(name, self.height);
        self.apply(&mut rack);
        rack
    }
}

const fn kind(
    key: &'static str,
    label: &'static str,
    hint: &'static str,
    height: i32,
    posts: PostType,
    width_in: f64,
    depth_mm: Option<f64>,
) -> RackKind {
    RackKind { key, label, hint, height, posts, width_in, depth_mm }
}

/// The kinds of rack on offer. The keys are stored in files.
pub static RACK_KINDS: [RackKind; 7] = {
    use PostType::*;
    [
        kind(
            "std-42u",
            "42U enclosed, 19-inch",
            "Full-height data centre cabinet",
            42,
            FourPost,
            19.,
            Some(900.),
        ),
        kind("std-24u", "24U 4-post, 19-inch", "Half-height network cabinet", 24, FourPost, 19., Some(550.)),
        kind(
            "std-24u-deep",
            "24U server, 19-inch",
            "Half-height server cabinet",
            24,
            FourPost,
            19.,
            Some(915.),
        ),
        kind(
            "open-42u",
            "42U open 2-post, 19-inch",
            "Relay rack for telecoms and patching",
            42,
            TwoPost,
            19.,
            None,
        ),
        kind("wall-12u", "12U wall-mount, 19-inch", "Small office or closet", 12, Wall, 19., Some(400.)),
        kind("wall-6u", "6U wall-mount, 19-inch", "Home lab or branch", 6, Wall, 19., Some(300.)),
        kind("wide-42u", "42U 4-post, 23-inch", "Wide carrier cabinet", 42, FourPost, 23., Some(900.)),
    ]
};

/// Finds a kind of rack by its key.
pub fn rack_kind(key: &str) -> Option<&'static RackKind> {
    RACK_KINDS.iter().find(|k| k.key == key)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::{gear::*, placement::Space};

    #[test]
    fn every_kind_of_gear_fits_an_empty_full_size_rack() {
        let rack = rack_kind("std-42u").unwrap().rack("R");
        for g in &GEAR {
            assert!(Space::new(&rack, []).fit(&g.slot(1, g.span_in(42)), None).is_ok(), "{}", g.key);
            assert!(g.depth_mm.is_none_or(|d| d > 0. && d <= 900.), "{}", g.key);
            assert!(!g.label.is_empty() && !g.summary().is_empty());
        }
        assert_eq!(GEAR.iter().map(|g| g.key).collect::<HashSet<_>>().len(), GEAR.len());
        assert_eq!(RACK_KINDS.iter().map(|k| k.key).collect::<HashSet<_>>().len(), RACK_KINDS.len());
    }

    #[test]
    fn a_new_unit_carries_its_ports_and_figures() {
        let switch = gear("sw-48").unwrap().device("sw-1", "l".into());
        assert_eq!(switch.interfaces.len(), 48);
        assert_eq!(switch.interfaces[47].name, "Gi1/0/48");
        assert_eq!((switch.watts, switch.depth_mm, switch.ru_span), (Some(120.), Some(380.), Some(1)));
        assert!(is_parked(&switch) && !has_slot(&switch));
        assert_eq!(gear("server-1u").unwrap().port_name(0), "nic0");
        assert_eq!(gear("sw-48").unwrap().summary(), "1U · 48 ports · 120 W · 5 kg · 380 mm deep");
    }

    #[test]
    fn strips_have_outlets_and_managers_are_marked() {
        let strip = gear("pdu").unwrap().device("p", "l".into());
        assert!(is_pdu(&strip) && is_power_port(&strip, &strip.interfaces[0]));
        assert!(is_rack_ups(&gear("ups").unwrap().device("u", "l".into())));
        assert!(!is_rack_ups(&gear("psu").unwrap().device("PSU shelf", "l".into())));
        assert!(is_cable_manager(&gear("vcm").unwrap().device("anything", "l".into())));
    }

    #[test]
    fn an_open_rack_has_no_depth_limit() {
        let mut rack = rack_kind("std-42u").unwrap().rack("R");
        assert_eq!(rack.depth_mm, Some(900.));
        rack_kind("open-42u").unwrap().apply(&mut rack);
        assert_eq!((rack.depth_mm, rack.name.as_str()), (None, "R"));
    }
}
