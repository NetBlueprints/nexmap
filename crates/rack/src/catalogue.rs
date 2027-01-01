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
    Telecom,
    PowerAndCable,
    Patching,
    Fittings,
}

impl Group {
    pub const ALL: [Self; 7] = [
        Self::Switches,
        Self::Network,
        Self::Compute,
        Self::PowerAndCable,
        Self::Patching,
        Self::Telecom,
        Self::Fittings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Switches => "Switches",
            Self::Network => "Network",
            Self::Compute => "Compute",
            Self::Telecom => "Telecom",
            Self::PowerAndCable => "Power and cable",
            Self::Patching => "Patching",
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
    /// The look a new one gets, where it is not the type's usual one.
    pub look: Option<&'static str>,
    /// Of its ports, how many at the end are uplinks, and what the first is called.
    uplinks: (usize, &'static str, usize),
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
        let (count, prefix, first) = self.uplinks;
        match index.checked_sub(self.ports - count) {
            Some(uplink) => format!("{prefix}{}", first + uplink),
            None => format!("{}{}", self.first_port.0, self.first_port.1 + index),
        }
    }

    /// A new unit, not yet in a rack or on the network diagram.
    pub fn device(&self, name: impl Into<String>, layer: Id) -> Device {
        // Said wherever the drawing shows it, so that a cable that does not go in is never
        // offered, and one asks what belongs in between. Telephone and test ports have many shapes.
        let connector = |name: &str| match self.device_type {
            DeviceType::Ups => Some("C13"),
            DeviceType::PatchPanel => self.first_port.0.is_empty().then_some("RJ45"),
            _ => match name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '/') {
                // Where the switch gives power, its ports say so.
                "Gi" if self.label.contains("PoE switch") => Some("RJ45 PoE"),
                "eth" | "nic" | "ge" | "Gi" => Some("RJ45"),
                "Te" => Some("SFP+"),
                "Twe" => Some("SFP28"),
                _ => None,
            },
        };
        let some = |value: f64| (value > 0.).then_some(value);
        let mut device = Device {
            name: name.into(),
            look: self.look.map(str::to_owned),
            ru_span: Some(self.span),
            mount: Some(if self.rail { Mount::Rail } else { Mount::Rack }),
            watts: some(self.watts),
            weight_kg: some(self.weight_kg),
            depth_mm: self.depth_mm,
            rated_watts: self.output_watts,
            rack_accessory: self.cable_manager.then_some(RackAccessory::CableManager),
            interfaces: (0..self.ports)
                .map(|i| {
                    let name = self.port_name(i);
                    Interface { kind: connector(&name).map(str::to_owned), ..Interface::new(name) }
                })
                .collect(),
            ..Device::new(self.device_type.clone(), PARKED, PARKED, layer)
        };
        crate::backs::compose(self, &mut device);
        device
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
    look: None,
    uplinks: (0, "", 0),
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
        // Parts too thin to matter are given as no depth.
        depth_mm: if depth_mm > 0. { Some(depth_mm) } else { None },
        ..PART
    }
}

impl Gear {
    const fn named(self, name: &'static str) -> Self {
        Self { name: Some(name), ..self }
    }

    const fn look(self, look: &'static str) -> Self {
        Self { look: Some(look), ..self }
    }

    /// Faster ports after the rest, which the total then includes.
    const fn uplinks(self, count: usize, prefix: &'static str, first: usize) -> Self {
        Self { ports: self.ports + count, uplinks: (count, prefix, first), ..self }
    }

    /// How many of its ports, at the end, are uplinks.
    pub(crate) const fn uplink_count(&self) -> usize {
        self.uplinks.0
    }

    const fn output(self, watts: f64) -> Self {
        Self { output_watts: Some(watts), ..self }
    }

    const fn on_rail(self) -> Self {
        Self { rail: true, depth_mm: None, ..self }
    }

    const fn full(self) -> Self {
        Self { full_height: true, ..self }
    }

    const fn manager(self) -> Self {
        Self { cable_manager: true, ..self }
    }
}

/// Everything in the library, in display order. Figures are typical of the kind,
/// not of any one maker's product.
pub static GEAR: [Gear; 120] = {
    use DeviceType::*;
    use Group::*;
    [
        unit("sw-48", "48-port switch", &Switch, Switches, 1, gigabit(48), (120., 5., 380.)).look("rack-48"),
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
            .look("fibre")
        },
        unit(
            "sw-48-up",
            "48-port PoE switch, 4 uplinks",
            &Switch,
            Switches,
            1,
            gigabit(48),
            (180., 6.5, 440.),
        )
        .uplinks(4, "Te1/1/", 1)
        .look("rack-48"),
        unit(
            "sw-24-up",
            "24-port PoE switch, 4 uplinks",
            &Switch,
            Switches,
            1,
            gigabit(24),
            (110., 5., 380.),
        )
        .uplinks(4, "Te1/1/", 1),
        unit(
            "sw-24-sfp",
            "Fibre switch (24× 10G)",
            &Switch,
            Switches,
            1,
            Ports(24, "Te1/0/", 1),
            (110., 6., 400.),
        )
        .look("fibre"),
        unit(
            "sw-leaf",
            "Leaf switch (48× 25G, 8× 100G)",
            &Switch,
            Switches,
            1,
            Ports(48, "Twe1/0/", 1),
            (300., 9.5, 520.),
        )
        .uplinks(8, "Hu1/0/", 49)
        .named("Leaf")
        .look("fibre"),
        unit(
            "sw-spine-64",
            "Spine switch (64× 100G, 2U)",
            &Switch,
            Switches,
            2,
            Ports(64, "Hu1/0/", 1),
            (900., 16., 620.),
        )
        .named("Spine")
        .look("fibre"),
        unit(
            "sw-san",
            "Storage switch (24× FC)",
            &Switch,
            Switches,
            1,
            Ports(24, "fc1/", 1),
            (90., 7., 440.),
        )
        .named("SAN switch")
        .look("fibre"),
        unit("sw-chassis-7", "Chassis switch (7U)", &Switch, Switches, 7, gigabit(144), (1400., 45., 420.))
            .look("chassis"),
        unit(
            "sw-chassis-13",
            "Chassis switch (13U)",
            &Switch,
            Switches,
            13,
            Ports(288, "Te1/", 1),
            (3800., 125., 820.),
        )
        .look("chassis"),
        unit("router", "Router", &Router, Network, 1, gigabit(8), (80., 4., 280.)).look("rack"),
        unit("firewall", "Firewall", &Firewall, Network, 1, Ports(6, "eth", 0), (60., 4., 260.)).look("rack"),
        unit("lb", "Load balancer", &LoadBalancer, Network, 1, Ports(4, "Te1/", 1), (100., 5., 550.))
            .look("rack"),
        unit("wlc", "WLAN controller", &WirelessController, Network, 1, gigabit(4), (60., 4., 230.)),
        Gear {
            name: Some("Console"),
            ..unit("console", "Console server", &Switch, Network, 1, Ports(16, "tty", 1), (25., 3., 220.))
        },
        unit("router-2u", "Router (2U)", &Router, Network, 2, gigabit(12), (250., 12., 480.)).look("rack"),
        unit(
            "router-chassis",
            "Chassis router (10U)",
            &Router,
            Network,
            10,
            Ports(80, "Hu0/", 0),
            (3200., 110., 800.),
        )
        .look("chassis"),
        unit("firewall-2u", "Firewall (2U)", &Firewall, Network, 2, Ports(16, "eth", 0), (350., 14., 600.))
            .uplinks(8, "Te1/", 1)
            .look("rack"),
        unit(
            "firewall-chassis",
            "Chassis firewall (5U)",
            &Firewall,
            Network,
            5,
            Ports(48, "eth", 1),
            (1600., 55., 650.),
        )
        .look("chassis"),
        unit("sdwan", "SD-WAN edge", &SdwanEdge, Network, 1, Ports(8, "ge", 1), (60., 3.5, 260.))
            .look("rack"),
        unit("vpn", "VPN concentrator", &Firewall, Network, 1, Ports(6, "eth", 0), (120., 7., 450.))
            .named("VPN"),
        unit("waf", "Web app firewall", &WebFirewall, Network, 1, Ports(4, "eth", 0), (150., 8., 500.)),
        unit(
            "ids",
            "Intrusion detection",
            &IntrusionDetection,
            Network,
            1,
            Ports(8, "mon", 1),
            (200., 9., 550.),
        ),
        unit(
            "nac",
            "Network access control",
            &AccessControl,
            Network,
            1,
            Ports(4, "eth", 0),
            (150., 8., 500.),
        ),
        unit("tap", "Network taps (8)", &NetworkTap, Network, 1, Ports(16, "", 1), (15., 3., 220.)),
        unit(
            "broker",
            "Packet broker (32× 10G)",
            &NetworkTap,
            Network,
            1,
            Ports(32, "Te1/", 1),
            (180., 8., 450.),
        )
        .named("Packet broker")
        .look("rack"),
        unit("console-48", "Console server (48)", &Switch, Network, 1, Ports(48, "tty", 1), (40., 4., 260.))
            .named("Console"),
        unit("poe", "PoE midspan (24)", &PoeInjector, Network, 1, Ports(48, "", 1), (400., 5., 330.))
            .look("rack"),
        unit(
            "cellular",
            "Cellular gateway",
            &CellularRouter,
            Network,
            1,
            Ports(4, "eth", 0),
            (30., 2.5, 220.),
        ),
        unit("time", "Time server", &TimeServer, Network, 1, Ports(4, "eth", 0), (30., 3.5, 300.)),
        unit("pbx", "Phone system (2U)", &PhoneSystem, Telecom, 2, Ports(24, "ext", 1), (120., 9., 380.)),
        unit(
            "converter",
            "Media converter chassis (2U)",
            &MediaConverter,
            Telecom,
            2,
            Ports(28, "", 1),
            (90., 6., 300.),
        )
        .look("chassis"),
        unit(
            "olt-1u",
            "Fibre access node (1U, 16 PON)",
            &Olt,
            Telecom,
            1,
            Ports(16, "PON", 1),
            (130., 5.5, 260.),
        )
        .uplinks(4, "Te0/", 1)
        .look("rack"),
        unit("olt", "Fibre access chassis (7U)", &Olt, Telecom, 7, Ports(64, "PON", 1), (900., 35., 290.)),
        unit("dslam", "DSL access chassis (6U)", &Dslam, Telecom, 6, Ports(192, "dsl", 1), (700., 30., 280.)),
        unit(
            "dslam-2u",
            "DSL access node (2U, 48)",
            &Dslam,
            Telecom,
            2,
            Ports(48, "dsl", 1),
            (110., 7., 280.),
        )
        .look("cabinet"),
        unit(
            "wdm",
            "Optical transport (3U)",
            &OpticalMux,
            Telecom,
            3,
            Ports(20, "och", 1),
            (350., 18., 280.),
        ),
        unit(
            "wdm-passive",
            "Passive optical multiplexer",
            &OpticalMux,
            Telecom,
            1,
            Ports(18, "ch", 1),
            (0., 2.5, 200.),
        )
        .look("passive"),
        unit("server-2u", "Server (2U)", &Server, Compute, 2, Ports(2, "nic", 0), (400., 24., 750.))
            .look("rack-2u"),
        unit("server-1u", "Server (1U)", &Server, Compute, 1, Ports(2, "nic", 0), (250., 16., 740.))
            .look("rack-1u"),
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
            .look("rack-1u")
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
            .look("blade")
        },
        Gear {
            name: Some("GPU server"),
            ..unit("gpu-4u", "GPU server (4U)", &Server, Compute, 4, Ports(4, "nic", 0), (2000., 45., 850.))
                .look("gpu")
        },
        unit("storage", "Storage (4U)", &Storage, Compute, 4, Ports(2, "nic", 0), (300., 38., 700.)),
        unit("nas-1u", "NAS (1U, 4-bay)", &Nas, Compute, 1, Ports(2, "nic", 0), (80., 8., 330.)).look("rack"),
        Gear {
            name: Some("Tape library"),
            ..unit("tape", "Tape library (2U)", &Storage, Compute, 2, Ports(1, "eth", 0), (80., 18., 750.))
                .look("tape")
        },
        Gear { depth_mm: None, ..unit("pc", "PC", &EndUser, Compute, 1, Ports(1, "eth", 0), (200., 8., 0.)) },
        unit(
            "server-2u-storage",
            "Storage server (2U, 24 bays)",
            &Server,
            Compute,
            2,
            Ports(4, "nic", 0),
            (450., 30., 760.),
        )
        .named("Server")
        .look("rack-2u"),
        unit(
            "server-multi",
            "Four-node server (2U)",
            &Server,
            Compute,
            2,
            Ports(8, "nic", 0),
            (1600., 40., 800.),
        )
        .named("Server")
        .look("multi-node"),
        unit("server-4u", "Server (4U)", &Server, Compute, 4, Ports(4, "nic", 0), (900., 45., 760.)),
        unit(
            "blade-10u",
            "Blade chassis (10U)",
            &Server,
            Compute,
            10,
            Ports(0, "nic", 0),
            (4500., 200., 850.),
        )
        .named("Blade chassis")
        .look("blade"),
        unit("gpu-8u", "GPU server (8U)", &Server, Compute, 8, Ports(8, "nic", 0), (8000., 120., 890.))
            .named("GPU server")
            .look("gpu"),
        unit(
            "storage-flash",
            "Flash array (2U)",
            &Storage,
            Compute,
            2,
            Ports(4, "nic", 0),
            (500., 24., 700.),
        )
        .look("flash"),
        unit(
            "storage-dense",
            "Top-loading storage (4U)",
            &Storage,
            Compute,
            4,
            Ports(2, "nic", 0),
            (700., 85., 890.),
        )
        .look("top-loading"),
        unit("nas-2u", "NAS (2U, 8-bay)", &Nas, Compute, 2, Ports(4, "nic", 0), (150., 15., 550.))
            .look("rack"),
        unit("tape-6u", "Tape library (6U)", &Storage, Compute, 6, Ports(2, "eth", 0), (200., 45., 800.))
            .named("Tape library")
            .look("tape"),
        unit(
            "recorder",
            "Video recorder (2U)",
            &VideoRecorder,
            Compute,
            2,
            Ports(2, "eth", 0),
            (120., 12., 450.),
        )
        .look("rack"),
        unit(
            "recorder-1u",
            "Video recorder (1U)",
            &VideoRecorder,
            Compute,
            1,
            Ports(1, "eth", 0),
            (50., 6., 380.),
        )
        .look("rack"),
        unit("media", "Media player (1U)", &MediaPlayer, Compute, 1, Ports(1, "eth", 0), (30., 4., 300.))
            .look("rack"),
        unit(
            "amplifier",
            "Audio amplifier (2U)",
            &MediaPlayer,
            Compute,
            2,
            Ports(1, "eth", 0),
            (300., 12., 400.),
        )
        .named("Amplifier")
        .look("rack"),
        unit("workstation", "Workstation (4U)", &EndUser, Compute, 4, Ports(1, "eth", 0), (500., 20., 500.))
            .named("Workstation"),
        Gear {
            output_watts: Some(3000.),
            ..unit("ups", "UPS (2U, 3 kVA)", &Ups, PowerAndCable, 2, NONE, (0., 30., 650.)).look("rack")
        },
        Gear {
            output_watts: Some(600.),
            ..unit("ups-1u", "UPS (1U, 1 kVA)", &Ups, PowerAndCable, 1, NONE, (0., 13., 245.)).look("rack")
        },
        Gear {
            output_watts: Some(10_000.),
            ..unit("ups-6u", "UPS (6U, 10 kVA)", &Ups, PowerAndCable, 6, NONE, (0., 110., 710.)).look("rack")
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
        unit("ups-3u", "UPS (3U, 5 kVA)", &Ups, PowerAndCable, 3, NONE, (0., 55., 680.))
            .look("rack")
            .output(4500.),
        unit("ups-battery", "Battery pack (2U)", &Ups, PowerAndCable, 2, NONE, (0., 38., 650.))
            .named("Battery pack")
            .look("battery"),
        unit("ups-battery-3u", "Battery pack (3U)", &Ups, PowerAndCable, 3, NONE, (0., 75., 680.))
            .named("Battery pack")
            .look("battery"),
        unit("transfer", "Transfer switch (1U)", &Ups, PowerAndCable, 1, Ports(8, "C13-", 1), (0., 4., 240.))
            .uplinks(1, "C19-", 1)
            .named("Transfer switch")
            .look("transfer"),
        unit(
            "pdu-1u",
            "PDU, level (1U, 8 outlets)",
            &Ups,
            PowerAndCable,
            1,
            Ports(8, "C13-", 1),
            (0., 2., 60.),
        )
        .named("PDU")
        .look("strip"),
        unit(
            "pdu-2u",
            "PDU, level (2U, 16 outlets)",
            &Ups,
            PowerAndCable,
            2,
            Ports(14, "C13-", 1),
            (0., 5., 200.),
        )
        .uplinks(2, "C19-", 1)
        .named("PDU")
        .look("strip"),
        unit(
            "pdu-half",
            "PDU, half height (0U)",
            &Ups,
            PowerAndCable,
            20,
            Ports(16, "C13-", 1),
            (0., 3.5, 0.),
        )
        .on_rail()
        .named("PDU"),
        unit(
            "pdu-mixed",
            "PDU, 36 C13 and 6 C19 (0U)",
            &Ups,
            PowerAndCable,
            42,
            Ports(36, "C13-", 1),
            (0., 7.5, 0.),
        )
        .uplinks(6, "C19-", 1)
        .on_rail()
        .full()
        .named("PDU"),
        unit("dc-shelf", "Rectifier shelf (2U, 48 V)", &Ups, PowerAndCable, 2, NONE, (0., 14., 380.))
            .named("Rectifier shelf")
            .look("rectifier"),
        unit("dc-breakers", "Breaker panel (1U, DC)", &Ups, PowerAndCable, 1, NONE, (0., 4., 200.))
            .named("Breaker panel")
            .look("breakers"),
        unit("dc-breakers-2u", "Breaker panel (2U, DC)", &Ups, PowerAndCable, 2, NONE, (0., 8., 250.))
            .named("Breaker panel")
            .look("breakers"),
        unit("cable-mgr-2u", "Cable manager (2U)", &Generic, PowerAndCable, 2, NONE, (0., 1.6, 0.))
            .manager()
            .named("Cable manager"),
        unit("duct", "Finger duct (1U)", &Generic, PowerAndCable, 1, NONE, (0., 1.2, 0.))
            .manager()
            .named("Finger duct")
            .look("duct"),
        unit("duct-2u", "Finger duct (2U)", &Generic, PowerAndCable, 2, NONE, (0., 2., 0.))
            .manager()
            .named("Finger duct")
            .look("duct"),
        unit("lacing", "Lacing bar", &Generic, PowerAndCable, 1, NONE, (0., 0.4, 0.))
            .manager()
            .named("Lacing bar")
            .look("lacing"),
        unit("earth", "Earth bar", &Generic, PowerAndCable, 1, NONE, (0., 1.2, 0.))
            .named("Earth bar")
            .look("earth"),
        unit("patch-24", "Patch panel (24)", &PatchPanel, Patching, 1, Ports(24, "", 1), (0., 1.5, 30.)),
        unit("patch-48", "Patch panel (48)", &PatchPanel, Patching, 1, Ports(48, "", 1), (0., 2.5, 110.))
            .look("copper-48"),
        Gear {
            name: Some("Fibre panel"),
            ..unit(
                "fibre",
                "Fibre panel (24 LC)",
                &PatchPanel,
                Patching,
                1,
                Ports(24, "LC", 1),
                (0., 2.5, 230.),
            )
            .look("fibre")
        },
        Gear {
            name: Some("Fibre enclosure"),
            ..unit(
                "fibre-48",
                "Fibre enclosure (48 LC)",
                &PatchPanel,
                Patching,
                1,
                Ports(48, "LC", 1),
                (0., 3.5, 280.),
            )
            .look("fibre")
        },
        unit("patch-12", "Patch panel (12)", &PatchPanel, Patching, 1, Ports(12, "", 1), (0., 1., 30.)),
        unit(
            "patch-48-2u",
            "Patch panel (48, 2U)",
            &PatchPanel,
            Patching,
            2,
            Ports(48, "", 1),
            (0., 3., 40.),
        )
        .look("copper-48"),
        unit(
            "patch-24-angled",
            "Angled patch panel (24)",
            &PatchPanel,
            Patching,
            1,
            Ports(24, "", 1),
            (0., 1.6, 90.),
        )
        .look("angled"),
        unit(
            "patch-48-angled",
            "Angled patch panel (48, 2U)",
            &PatchPanel,
            Patching,
            2,
            Ports(48, "", 1),
            (0., 3.2, 90.),
        )
        .look("angled"),
        unit("patch-voice", "Voice panel (50)", &PatchPanel, Patching, 1, Ports(50, "", 1), (0., 2., 110.))
            .named("Voice panel")
            .look("voice"),
        unit(
            "patch-coax",
            "Coax panel (16 BNC)",
            &PatchPanel,
            Patching,
            1,
            Ports(16, "BNC", 1),
            (0., 1.4, 50.),
        )
        .named("Coax panel")
        .look("coax"),
        unit(
            "fibre-12",
            "Fibre panel (12 SC)",
            &PatchPanel,
            Patching,
            1,
            Ports(12, "SC", 1),
            (0., 2.2, 200.),
        )
        .named("Fibre panel")
        .look("fibre"),
        unit(
            "fibre-cassettes",
            "Fibre cassettes (48 LC pairs, 1U)",
            &PatchPanel,
            Patching,
            1,
            Ports(48, "LC", 1),
            (0., 3.8, 430.),
        )
        .named("Fibre cassettes")
        .look("cassette"),
        unit(
            "fibre-mpo",
            "Fibre cassettes (32 MPO, 1U)",
            &PatchPanel,
            Patching,
            1,
            Ports(32, "MPO", 1),
            (0., 3.5, 430.),
        )
        .named("Fibre cassettes")
        .look("cassette"),
        unit(
            "fibre-144",
            "Fibre frame (144 LC, 4U)",
            &PatchPanel,
            Patching,
            4,
            Ports(144, "LC", 1),
            (0., 11., 450.),
        )
        .named("Fibre frame")
        .look("cassette"),
        unit("slack", "Fibre slack tray", &Generic, Patching, 1, NONE, (0., 2., 250.))
            .named("Slack tray")
            .look("slack"),
        Gear {
            name: Some("KVM console"),
            ..unit("kvm", "KVM console drawer", &EndUser, Fittings, 1, Ports(1, "eth", 0), (30., 15., 600.))
        },
        Gear {
            depth_mm: None,
            name: Some("Blank"),
            ..unit("blank", "Blanking panel", &Generic, Fittings, 1, NONE, (0., 0.3, 0.)).look("blank")
        },
        Gear {
            depth_mm: None,
            name: Some("Brush panel"),
            ..unit("brush", "Brush panel", &Generic, Fittings, 1, NONE, (0., 0.4, 0.)).look("brush")
        },
        Gear {
            name: Some("Shelf"),
            ..unit("shelf", "Shelf (2U)", &Generic, Fittings, 2, NONE, (0., 3., 400.)).look("shelf")
        },
        unit("kvm-switch", "KVM switch (16)", &KvmSwitch, Fittings, 1, Ports(16, "pc", 1), (25., 3., 200.)),
        unit("rack-screen", "Rack screen (8U)", &EndUser, Fittings, 8, Ports(1, "eth", 0), (40., 7., 90.))
            .named("Rack screen")
            .look("rack-screen"),
        unit("blank-2u", "Blanking panel (2U)", &Generic, Fittings, 2, NONE, (0., 0.5, 0.))
            .named("Blank")
            .look("blank"),
        unit("blank-3u", "Blanking panel (3U)", &Generic, Fittings, 3, NONE, (0., 0.8, 0.))
            .named("Blank")
            .look("blank"),
        unit("vented", "Vented panel (1U)", &Generic, Fittings, 1, NONE, (0., 0.3, 0.))
            .named("Vented panel")
            .look("vented"),
        unit("vented-2u", "Vented panel (2U)", &Generic, Fittings, 2, NONE, (0., 0.5, 0.))
            .named("Vented panel")
            .look("vented"),
        unit("shelf-1u", "Shelf (1U)", &Generic, Fittings, 1, NONE, (0., 2.2, 350.))
            .named("Shelf")
            .look("shelf"),
        unit("shelf-deep", "Sliding shelf (1U, deep)", &Generic, Fittings, 1, NONE, (0., 6., 700.))
            .named("Sliding shelf")
            .look("shelf"),
        unit("drawer", "Storage drawer (2U)", &Generic, Fittings, 2, NONE, (0., 6., 400.))
            .named("Drawer")
            .look("drawer"),
        unit("drawer-4u", "Storage drawer (4U)", &Generic, Fittings, 4, NONE, (0., 9., 400.))
            .named("Drawer")
            .look("drawer"),
        unit("fans", "Fan tray (1U)", &Generic, Fittings, 1, NONE, (45., 3., 250.))
            .named("Fan tray")
            .look("fans"),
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
        if !crate::mounting::on_wall(rack) {
            rack.floor_mm = None;
        }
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

const fn bracket(key: &'static str, label: &'static str, hint: &'static str, height: i32) -> RackKind {
    let depth_mm = Some(crate::mounting::BRACKET_MM);
    RackKind { key, label, hint, height, posts: PostType::BracketUp, width_in: 19., depth_mm }
}

/// The kinds of rack on offer. The keys are stored in files.
pub static RACK_KINDS: [RackKind; 19] = {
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
        kind(
            "frame-42u",
            "42U open 4-post, 19-inch",
            "Bare frame for a room that is locked and cooled",
            42,
            OpenFrame,
            19.,
            Some(750.),
        ),
        kind(
            "wall-4u",
            "4U wall-mount, 19-inch",
            "A switch and a panel behind a door",
            4,
            Wall,
            19.,
            Some(300.),
        ),
        kind("wall-6u", "6U wall-mount, 19-inch", "Home lab or branch", 6, Wall, 19., Some(300.)),
        kind("wall-9u", "9U wall-mount, 19-inch", "One floor of a small office", 9, Wall, 19., Some(400.)),
        kind("wall-12u", "12U wall-mount, 19-inch", "Small office or closet", 12, Wall, 19., Some(400.)),
        kind(
            "wall-15u",
            "15U wall-mount, 19-inch",
            "A floor with cameras and Wi-Fi",
            15,
            Wall,
            19.,
            Some(500.),
        ),
        kind(
            "wall-18u",
            "18U wall-mount, 19-inch",
            "The most that goes on a wall",
            18,
            Wall,
            19.,
            Some(550.),
        ),
        kind(
            "wall-open-12u",
            "12U open wall frame, 19-inch",
            "Bare frame on a wall, for a room that is locked",
            12,
            WallOpen,
            19.,
            Some(450.),
        ),
        bracket("bracket-1u", "1U vertical bracket, 19-inch", "One switch flat against the wall", 1),
        bracket("bracket-2u", "2U vertical bracket, 19-inch", "A switch and its panel, flat on a wall", 2),
        bracket("bracket-3u", "3U vertical bracket, 19-inch", "Behind a counter or in a corridor", 3),
        bracket("bracket-4u", "4U vertical bracket, 19-inch", "A shop or home lab without a cabinet", 4),
        bracket("bracket-5u", "5U vertical bracket, 19-inch", "Stands about 250 mm off the wall", 5),
        bracket("bracket-6u", "6U vertical bracket, 19-inch", "The most that hangs like this", 6),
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
            let look = g.look.map(|key| g.device_type.look(key).is_some());
            assert_ne!(look, Some(false), "{} has a look its type does not", g.key);
            let names: HashSet<String> = (0..g.ports).map(|i| g.port_name(i)).collect();
            assert_eq!(names.len(), g.ports, "{}: every port has its own name", g.key);
        }
        assert_eq!(GEAR.iter().map(|g| g.key).collect::<HashSet<_>>().len(), GEAR.len());
        assert_eq!(RACK_KINDS.iter().map(|k| k.key).collect::<HashSet<_>>().len(), RACK_KINDS.len());
    }

    #[test]
    fn a_new_unit_carries_its_ports_and_figures() {
        let switch = gear("sw-48").unwrap().device("sw-1", "l".into());
        assert_eq!(switch.interfaces[47].name, "Gi1/0/48");
        let behind = |p: &&Interface| p.side == Some(nexmap_model::Face::Rear);
        assert_eq!(switch.interfaces.iter().filter(|p| !behind(p)).count(), 48);
        assert_eq!(switch.interfaces.iter().filter(behind).count(), 4, "management, console, two inlets");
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

    /// What each kind's ports take, by the kinds of device and the first and last port.
    #[test]
    fn every_port_of_every_kind_of_gear_says_what_it_takes() {
        use nexmap_engine::fit::{Connector::*, connector};
        for gear in GEAR {
            let device = gear.device("x", "l".into());
            for port in device.interfaces.iter().take(gear.ports) {
                let found = connector(&device, port);
                let name = port.name.as_str();
                let want = match gear.device_type {
                    DeviceType::Ups => found.is_power(),
                    DeviceType::PatchPanel if name.starts_with("BNC") => matches!(found, Coax(_)),
                    DeviceType::PatchPanel if name.starts_with(|c: char| c.is_ascii_digit()) => found == Rj45,
                    DeviceType::PatchPanel => matches!(found, Fibre(_)),
                    _ if name.starts_with("tty") => matches!(found, Console(_)),
                    _ if name.starts_with("Hu") => matches!(found, WideCage(_)),
                    _ if ["eth", "nic", "ge", "Gi"].iter().any(|jack| name.starts_with(jack)) => {
                        found == Rj45
                    }
                    _ if name.starts_with('T') => matches!(found, Cage(cage) if cage.size.is_some()),
                    // Channels and KVM ports are of many shapes.
                    _ => matches!(found, Network { .. } | Fibre(_) | Cage(_) | Unknown),
                };
                assert!(want, "{} {name}: {found:?}", gear.key);
                assert!(
                    found != Unknown || matches!(gear.key, "kvm-switch" | "converter"),
                    "{} {name}",
                    gear.key
                );
            }
        }
    }

    /// Every way there is to make a cable, between every two kinds of gear.
    #[test]
    fn no_route_makes_a_cable_that_cannot_be() {
        use crate::cabling::{
            Plug, check_connect, connect, connect_all, first_free, following, move_end, used_ports,
        };
        use nexmap_engine::{LengthUnit::Metres, fit};
        use nexmap_model::{Document, PortRef};
        let connector = |d: &Document, at: &PortRef| {
            let device = d.devices.get(at.device_id.as_str()).unwrap();
            fit::connector(device, device.interface(at.iface_id.as_str()).unwrap())
        };
        // One of each that differs: many kinds have the same ports as others.
        let mut seen = HashSet::new();
        let mut kinds: Vec<&Gear> = GEAR.iter().filter(|g| g.ports > 0).collect();
        kinds.retain(|gear| {
            let device = gear.device("x", "l".into());
            seen.insert([0, gear.ports - 1].map(|i| fit::connector(&device, &device.interfaces[i])))
        });
        assert!(kinds.len() > 8);
        let mut refused = 0;
        for &one in &kinds {
            for &other in &kinds {
                let mut d = Document::new("Pairs");
                let mut ports = Vec::new();
                for (id, gear) in [("a", one), ("b", other)] {
                    let mut device = gear.device(id, "l".into());
                    device.id = id.into();
                    // The first, the last and one in a power supply.
                    let last = device.interfaces.len() - 1;
                    device.interfaces.push(Interface { id: Id::new(), ..Interface::new("PSU-A") });
                    for i in [0, last, last + 1] {
                        ports.push(PortRef {
                            device_id: id.into(),
                            iface_id: device.interfaces[i].id.clone(),
                        });
                    }
                    d.devices.insert(device);
                }
                let (near, far) = ports.split_at(3);
                for a in near {
                    for b in far {
                        let good = fit::fits(connector(&d, a), connector(&d, b));
                        assert_eq!(check_connect(&d, a, b).is_ok(), good);
                        refused += usize::from(!good);
                        let mut after = d.clone();
                        assert_eq!(connect(&mut after, a.clone(), b.clone(), "#000", Metres).is_ok(), good);
                        let pair = [(b.clone(), a.clone())];
                        assert!(connect_all(&mut after, &pair, "#000", Metres).is_err());
                        let pairs = following(&d, a, b);
                        assert!(pairs.iter().all(|(a, b)| fit::check_ports(&d, a, b).is_ok()));
                        // Moving an end there is no way round it.
                        for start in far.iter().filter(|start| *start != b) {
                            let mut after = d.clone();
                            if let Ok(id) = connect(&mut after, a.clone(), start.clone(), "#000", Metres) {
                                let moved = move_end(&mut after, id.as_str(), Plug::B, b.clone(), Metres);
                                assert_eq!(moved.is_ok(), good);
                            }
                        }
                    }
                    let target = d.devices.get("b").unwrap();
                    if let Some(b) = first_free(target, &used_ports(&d), Some(connector(&d, a))) {
                        assert!(fit::check_ports(&d, a, &b).is_ok());
                    }
                }
            }
        }
        assert!(refused > 100, "{refused}");
    }

    #[test]
    fn uplinks_follow_the_other_ports_and_a_level_strip_is_a_strip() {
        let leaf = gear("sw-leaf").unwrap();
        assert_eq!((leaf.port_name(47), leaf.port_name(48)), ("Twe1/0/48".into(), "Hu1/0/49".into()));
        let strip = gear("pdu-1u").unwrap().device("Anything", "l".into());
        assert!(is_pdu(&strip) && !is_rack_ups(&strip) && !needs_power_cord(&strip));
        let battery = gear("ups-battery").unwrap().device("Anything", "l".into());
        assert!(!is_pdu(&battery) && !is_rack_ups(&battery));
    }

    #[test]
    fn an_open_rack_has_no_depth_limit() {
        let mut rack = rack_kind("std-42u").unwrap().rack("R");
        assert_eq!(rack.depth_mm, Some(900.));
        rack_kind("open-42u").unwrap().apply(&mut rack);
        assert_eq!((rack.depth_mm, rack.name.as_str()), (None, "R"));
    }
}
