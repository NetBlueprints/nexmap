//! Real models offered for a device, with what their makers publish about them.

use nexmap_model::{Device, DeviceType, Interface};

pub struct Hardware {
    pub vendor: &'static str,
    pub model: &'static str,
    kind: &'static str,
    span: i32,
    ports: usize,
    /// Watts drawn, weight in kilograms, depth in millimetres and watts supplied.
    /// Zero where the maker gives no figure.
    figures: [f64; 4],
}

const fn hardware(
    vendor: &'static str,
    model: &'static str,
    kind: &'static str,
    span: i32,
    ports: usize,
    figures: [f64; 4],
) -> Hardware {
    Hardware { vendor, model, kind, span, ports, figures }
}

#[rustfmt::skip]
pub static HARDWARE: [Hardware; 36] = [
    hardware("Cisco", "Catalyst 9300-24T", "switch", 1, 24, [350., 5., 449., 0.]),
    hardware("Cisco", "Catalyst 9300-48P", "switch", 1, 48, [715., 6.6, 449., 0.]),
    hardware("Cisco", "Nexus 9336C-FX2", "switch", 1, 36, [650., 9., 622., 0.]),
    hardware("Arista", "7050SX3-48YC8", "switch", 1, 48, [250., 7., 468., 0.]),
    hardware("Juniper", "EX4300-48T", "switch", 1, 48, [350., 5.5, 445., 0.]),
    hardware("Ubiquiti", "USW-Pro-48", "switch", 1, 48, [60., 5., 285., 0.]),
    hardware("HPE Aruba", "6300M 48G", "switch", 1, 48, [500., 6., 385., 0.]),
    hardware("Netgear", "GS724T", "switch", 1, 24, [30., 3., 169., 0.]),
    hardware("Cisco", "ISR 4331", "router", 1, 3, [100., 6., 438., 0.]),
    hardware("Cisco", "ASR 1001-X", "router", 1, 6, [250., 12., 462., 0.]),
    hardware("Juniper", "MX204", "router", 1, 8, [400., 9., 519., 0.]),
    hardware("MikroTik", "CCR2004-16G", "router", 1, 16, [60., 3., 210., 0.]),
    hardware("Palo Alto", "PA-3220", "firewall", 1, 8, [150., 9., 522., 0.]),
    hardware("Fortinet", "FortiGate 100F", "firewall", 1, 22, [40., 4., 254., 0.]),
    hardware("Cisco", "Firepower 1140", "firewall", 1, 12, [100., 6., 269., 0.]),
    hardware("Netgate", "6100 (pfSense)", "firewall", 1, 6, [35., 3., 254., 0.]),
    hardware("F5", "BIG-IP i2800", "load-balancer", 1, 8, [300., 11., 572., 0.]),
    hardware("Cisco", "Catalyst 9800-40", "wireless-controller", 1, 4, [250., 8., 495., 0.]),
    hardware("Cisco", "Catalyst 9800-L", "wireless-controller", 1, 6, [87., 1.8, 230., 0.]),
    hardware("Dell", "PowerEdge R650", "server", 1, 4, [700., 18., 758., 0.]),
    hardware("Dell", "PowerEdge R750", "server", 2, 4, [1100., 28., 758., 0.]),
    hardware("HPE", "ProLiant DL360 Gen11", "server", 1, 4, [800., 18., 753., 0.]),
    hardware("HPE", "ProLiant DL380 Gen11", "server", 2, 4, [1200., 28., 727., 0.]),
    hardware("Supermicro", "SYS-1029U", "server", 1, 2, [750., 18., 724., 0.]),
    hardware("Lenovo", "ThinkSystem SR650", "server", 2, 4, [1100., 27., 764., 0.]),
    hardware("Supermicro", "SYS-5019D-FN8TP", "server", 1, 8, [0., 3.6, 249., 0.]),
    hardware("Synology", "RS3621xs+", "storage", 2, 4, [350., 16., 724., 0.]),
    hardware("Dell", "PowerVault ME5024", "storage", 2, 4, [580., 30., 548., 0.]),
    hardware("NetApp", "FAS2750", "storage", 2, 8, [450., 24., 483., 0.]),
    hardware("Synology", "RS422+", "storage", 1, 2, [38., 4.4, 328., 0.]),
    hardware("APC", "Smart-UPS SRT 2200", "ups", 2, 0, [0., 23., 584., 0.]),
    hardware("Eaton", "5PX 3000", "ups", 2, 0, [0., 28., 648., 2700.]),
    hardware("CyberPower", "OR1500LCDRM1U", "ups", 1, 0, [0., 13., 389., 900.]),
    hardware("CyberPower", "OR600ERM1U", "ups", 1, 0, [0., 7.8, 235., 360.]),
    hardware("Panduit", "24-port Cat6 patch", "patch-panel", 1, 24, [0., 1.5, 30., 0.]),
    hardware("Panduit", "48-port Cat6 patch", "patch-panel", 1, 48, [0., 2.5, 0., 0.]),
];

impl Hardware {
    pub fn device_type(&self) -> DeviceType {
        DeviceType::from(self.kind)
    }

    /// The models for a type of device. A NAS is storage, so it is offered those.
    pub fn for_type(kind: &DeviceType) -> impl Iterator<Item = &'static Self> + use<> {
        let wanted = if *kind == DeviceType::Nas { DeviceType::Storage } else { kind.clone() };
        HARDWARE.iter().filter(move |h| h.kind == wanted.as_str())
    }

    /// Such as "1U, 48 ports, 715 W".
    pub fn summary(&self) -> String {
        let mut parts = vec![format!("{}U", self.span)];
        if self.ports > 0 {
            parts.push(format!("{} ports", self.ports));
        }
        if self.figures[0] > 0. {
            parts.push(format!("{} W", self.figures[0]));
        }
        parts.join(", ")
    }

    /// Fills in the details of a device. Ports are added only when it has none, so
    /// that links keep the ones they use.
    pub fn apply(&self, device: &mut Device) {
        let known = |figure: f64| (figure > 0.).then_some(figure);
        let [watts, weight, depth, output] = self.figures;
        device.vendor = Some(self.vendor.into());
        device.model = Some(self.model.into());
        device.ru_span = Some(self.span);
        device.watts = known(watts);
        device.weight_kg = known(weight);
        device.depth_mm = known(depth);
        device.rated_watts = known(output).or(device.rated_watts);
        if device.interfaces.is_empty() {
            device.interfaces = (1..=self.ports).map(|n| Interface::new(format!("Port {n}"))).collect();
        }
    }
}
