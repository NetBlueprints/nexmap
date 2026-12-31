//! The only way to make new objects, so each gets a fresh id and sane defaults.

use serde_json::Map;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use crate::*;

/// The newest `.nexmap` format this build reads, and the one it writes for a design that
/// has something of it. docs/FORMAT.md says when to raise it, and what else that takes.
pub const SCHEMA_VERSION: u32 = 15;
/// The format of every other design, so that older versions can go on opening it.
pub const PLAIN_VERSION: u32 = 8;
/// The oldest format whose readers may open and save what this build writes, without
/// losing anything or getting it wrong.
pub const MIN_READER: u32 = 8;
/// This version, as files name it.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Only said when it says something the format number does not.
pub(crate) fn min_reader() -> Option<u32> {
    Some(MIN_READER).filter(|least| *least != SCHEMA_VERSION)
}

pub const DEVICE_WIDTH: f64 = 56.;
pub const DEVICE_HEIGHT: f64 = 40.;
/// Largest coordinate or size, in scene pixels.
pub const MAX_COORD: f64 = 1e7;

/// The current time as the format stores it.
pub fn now() -> String {
    OffsetDateTime::now_utc().format(&Rfc3339).unwrap_or_default()
}

impl DeviceType {
    /// A wall outlet of a later version. This one cannot make any, but it follows a cable
    /// through them, and keeps them off the diagram and out of the lists of rack gear.
    pub fn is_wall_outlet(&self) -> bool {
        self.as_str() == "wall-outlet"
    }

    /// The same for one in this look. Some looks are a thing of their own: nobody calls a card
    /// terminal a till, and the real one would become "Till 2" beside it.
    pub fn label_in(&self, look: Option<&str>) -> &str {
        match (self, look) {
            (Self::PointOfSale, Some("card")) => "Card terminal",
            (Self::PointOfSale, Some("kiosk")) => "Kiosk",
            (Self::DoorController, Some("reader")) => "Card reader",
            (Self::DoorController, Some("keypad")) => "Keypad",
            (Self::DoorController, Some("lock")) => "Smart lock",
            _ => self.label(),
        }
    }

    /// The short name a new device of this type gets.
    pub fn label(&self) -> &str {
        match self {
            Self::Router => "Router",
            Self::Switch => "Switch",
            Self::Firewall => "Firewall",
            Self::AccessPoint => "AP",
            Self::WirelessController => "WLC",
            Self::Server => "Server",
            Self::Storage => "Storage",
            Self::LoadBalancer => "LB",
            Self::EndUser => "PC",
            Self::Printer => "Printer",
            Self::Iot => "IoT",
            Self::Isp => "ISP",
            Self::Cloud => "Cloud",
            Self::Vm => "VM",
            Self::Container => "Container",
            Self::Rack => "Rack",
            Self::PatchPanel => "Patch Panel",
            Self::Ups => "UPS",
            Self::Camera => "Camera",
            Self::Laptop => "Laptop",
            Self::IpPhone => "IP Phone",
            Self::Mobile => "Mobile",
            Self::Modem => "Modem",
            Self::Nas => "NAS",
            Self::Vpc => "VPC / VNet",
            Self::CloudSubnet => "Cloud Subnet",
            Self::InternetGateway => "Internet GW",
            Self::NatGateway => "NAT GW",
            Self::RouteTable => "Route Table",
            Self::SecurityGroup => "Security Group",
            Self::VpnGateway => "VPN GW",
            Self::Kubernetes => "Kubernetes",
            Self::ManagedDb => "Managed DB",
            Self::ObjectStorage => "Object Storage",
            Self::SdwanEdge => "SD-WAN",
            Self::CellularRouter => "Cellular router",
            Self::MediaConverter => "Media converter",
            Self::PoeInjector => "PoE injector",
            Self::NetworkTap => "Network tap",
            Self::KvmSwitch => "KVM switch",
            Self::TimeServer => "Time server",
            Self::PhoneSystem => "PBX",
            Self::SatelliteTerminal => "Satellite terminal",
            Self::MicrowaveLink => "Microwave link",
            Self::BaseStation => "Base station",
            Self::Dslam => "DSLAM",
            Self::Olt => "OLT",
            Self::Ont => "ONT",
            Self::OpticalMux => "Optical Mux",
            Self::IntrusionDetection => "IDS",
            Self::AccessControl => "NAC",
            Self::WebFirewall => "WAF",
            Self::Proxy => "Proxy",
            Self::PointOfSale => "Till",
            Self::DigitalSign => "Digital sign",
            Self::Tv => "TV",
            Self::ConferenceUnit => "Conference unit",
            Self::Projector => "Projector",
            Self::SetTopBox => "Set-top box",
            Self::MediaPlayer => "Media player",
            Self::Speaker => "Speaker",
            Self::VideoRecorder => "Video recorder",
            Self::Plc => "PLC",
            Self::Machine => "Machine",
            Self::IotGateway => "IoT gateway",
            Self::Sensor => "Sensor",
            Self::Meter => "Energy meter",
            Self::EvCharger => "EV charger",
            Self::DoorController => "Door controller",
            Self::Intercom => "Intercom",
            Self::SmartSpeaker => "Smart speaker",
            Self::Thermostat => "Thermostat",
            Self::Doorbell => "Doorbell",
            Self::Light => "Light",
            Self::GameConsole => "Game console",
            Self::Wearable => "Wearable",
            Self::Appliance => "Appliance",
            Self::WebApp => "Web app",
            Self::ApiGateway => "API gateway",
            Self::Serverless => "Function",
            Self::Queue => "Queue",
            Self::MessageBroker => "Message broker",
            Self::Cache => "Cache",
            Self::Cdn => "CDN",
            Self::Dns => "DNS",
            Self::Identity => "Identity",
            Self::SecretStore => "Secret store",
            Self::Monitoring => "Monitoring",
            Self::MailServer => "Mail server",
            Self::Repository => "Repository",
            Self::Generic | Self::Other(_) => "Node",
        }
    }
}

impl Layer {
    pub fn new(name: impl Into<String>, order: f64) -> Self {
        Self { id: Id::new(), name: name.into(), visible: true, locked: false, order, other: Map::new() }
    }
}

impl Interface {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), ..Self::default() }
    }
}

impl Device {
    /// The tallest gear there can be. Power strips and cable managers beside the units can be
    /// as high as the rack.
    pub const MAX_UNITS: i32 = 100;

    pub fn new(device_type: DeviceType, x: f64, y: f64, layer_id: Id) -> Self {
        Self {
            id: Id::new(),
            kind: DeviceKind::Device,
            name: device_type.label().to_owned(),
            device_type,
            look: None,
            x,
            y,
            width: DEVICE_WIDTH,
            height: DEVICE_HEIGHT,
            layer_id,
            vendor: None,
            model: None,
            role: None,
            location: None,
            location_id: None,
            management_ip: None,
            notes: None,
            description_html: None,
            icon_scale: None,
            label_height: None,
            fill: None,
            rack_id: None,
            ru: None,
            ru_span: None,
            mount: None,
            side: None,
            bay: None,
            watts: None,
            weight_kg: None,
            depth_mm: None,
            rack_accessory: None,
            topology_role: None,
            price_usd: None,
            airflow: None,
            power_feed: None,
            rated_amps: None,
            rated_volts: None,
            rated_phases: None,
            rated_watts: None,
            battery_wh: None,
            status: None,
            serial: None,
            asset_tag: None,
            owner: None,
            warranty_expiry: None,
            locked: None,
            z: None,
            group_id: None,
            parts: Vec::new(),
            redundancy: None,
            hostname: None,
            system: None,
            hardware: Vec::new(),
            pools: Vec::new(),
            wifi: Vec::new(),
            interfaces: Vec::new(),
            other: Map::new(),
        }
    }
}

impl DevicePart {
    pub fn new(kind: PartKind) -> Self {
        Self {
            id: Id::new(),
            kind,
            name: None,
            side: None,
            x: None,
            y: None,
            rows: None,
            pattern: None,
            watts: None,
            feed: None,
            empty: None,
            hot_swap: None,
            other: Map::new(),
        }
    }
}

impl Hardware {
    pub fn new(kind: HardwareKind, name: impl Into<String>) -> Self {
        let (count, size, notes) = (None, None, None);
        Self { id: Id::new(), kind, name: name.into(), count, size, notes, other: Map::new() }
    }
}

impl Hardware {
    /// "4 × WD Red Plus, 12 TB"
    pub fn words(&self) -> String {
        let mut words = match self.count.filter(|n| *n > 1) {
            Some(n) if self.name.trim().is_empty() => n.to_string(),
            Some(n) => format!("{n} \u{d7} {}", self.name.trim()),
            None => self.name.trim().to_owned(),
        };
        if let Some(size) = self.size.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            words = match (words.is_empty(), self.name.trim().is_empty()) {
                (true, _) => size.to_owned(),
                (_, true) => format!("{words} \u{d7} {size}"),
                _ => format!("{words}, {size}"),
            };
        }
        words
    }
}

impl Pool {
    pub fn new(name: impl Into<String>) -> Self {
        let (layout, size, notes) = (None, None, None);
        Self { id: Id::new(), name: name.into(), layout, size, notes, other: Map::new() }
    }
}

impl Wifi {
    pub fn new(name: impl Into<String>, vlan: Option<i64>) -> Self {
        Self { id: Id::new(), name: name.into(), vlan, guests: None, notes: None, other: Map::new() }
    }
}

impl MayReach {
    pub fn new(kind: ReachKind, to_id: Option<Id>) -> Self {
        Self { id: Id::new(), kind, to_id, only: None, other: Map::new() }
    }
}

impl PortLayout {
    /// The ports and parts of a device, without what belongs to that one: addresses, notes
    /// and VLANs.
    pub fn of(device: &Device, name: impl Into<String>) -> Self {
        let bare = |port: &Interface| Interface {
            ip: None,
            notes: None,
            vlan: None,
            tagged_vlans: Vec::new(),
            ..port.clone()
        };
        Self {
            id: Id::new(),
            name: name.into(),
            device_type: device.device_type.clone(),
            ru_span: device.ru_span,
            redundancy: device.redundancy.clone(),
            parts: device.parts.clone(),
            interfaces: device.interfaces.iter().map(bare).collect(),
            other: Map::new(),
        }
    }
}

impl Link {
    pub fn new(source_id: Id, target_id: Id, layer_id: Id) -> Self {
        Self {
            id: Id::new(),
            kind: LinkKind::Link,
            name: None,
            source_id,
            target_id,
            source_iface_id: None,
            target_iface_id: None,
            source_interface: None,
            target_interface: None,
            link_type: None,
            bandwidth: None,
            mode: None,
            inferred: None,
            layer_id,
            waypoints: None,
            arrow: None,
            style: None,
            color: None,
            width: None,
            routing: None,
            split_vlans: None,
            label_at: None,
            vlan: None,
            native_vlan: None,
            lacp: None,
            circuit_id: None,
            poe: None,
            speed_down: None,
            speed_up: None,
            as_is: None,
            other: Map::new(),
        }
    }
}

impl CanvasObject {
    fn with_content(bounds: Rect, layer_id: Id, content: ObjectContent) -> Self {
        Self {
            id: Id::new(),
            x: bounds.x,
            y: bounds.y,
            width: bounds.width,
            height: bounds.height,
            layer_id,
            z: None,
            locked: None,
            group_id: None,
            content,
            other: Map::new(),
        }
    }

    pub fn text(x: f64, y: f64, text: impl Into<String>, layer_id: Id) -> Self {
        let spans = vec![Span { text: text.into(), marks: Vec::new() }];
        Self::with_content(
            Rect { x, y, width: 160., height: 28. },
            layer_id,
            ObjectContent::Text {
                blocks: vec![Block::Paragraph { spans, align: None }],
                font_size: Some(14.),
                color: None,
                anchor: None,
                leader: None,
                rack_scope: None,
                role: None,
            },
        )
    }

    pub fn shape(bounds: Rect, shape: ShapeKind, layer_id: Id) -> Self {
        let content = ObjectContent::Shape { shape, label: None, fill: None, stroke: None };
        Self::with_content(bounds, layer_id, content)
    }

    /// `None` unless `href` is an embedded image. A link would make opening the
    /// file reach out to the network.
    pub fn image(bounds: Rect, href: String, layer_id: Id) -> Option<Self> {
        is_embedded_image(&href).then(|| Self {
            z: Some(-1000.),
            ..Self::with_content(bounds, layer_id, ObjectContent::Image { href, opacity: None })
        })
    }
}

/// Whether an image source is a `data:image/…` URI.
pub fn is_embedded_image(href: &str) -> bool {
    const PREFIX: &str = "data:image/";
    let Some(prefix) = href.get(..PREFIX.len()) else { return false };
    let subtype = &href[PREFIX.len()..];
    let end = subtype
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-')))
        .unwrap_or(subtype.len());
    prefix.eq_ignore_ascii_case(PREFIX) && end > 0 && subtype[end..].starts_with([';', ','])
}

impl Vlan {
    pub fn new(vlan_id: i64, name: impl Into<String>) -> Self {
        Self {
            may_reach: None,
            id: Id::new(),
            vlan_id,
            name: name.into(),
            color: None,
            zone: None,
            notes: None,
            other: Map::new(),
        }
    }
}

impl Subnet {
    pub fn new(cidr: impl Into<String>) -> Self {
        Self {
            may_reach: None,
            id: Id::new(),
            cidr: cidr.into(),
            name: None,
            gateway: None,
            vlan_id: None,
            zone: None,
            notes: None,
            other: Map::new(),
        }
    }
}

impl View {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: Id::new(),
            name: name.into(),
            hidden_layers: Vec::new(),
            camera: None,
            projection: None,
            other: Map::new(),
        }
    }
}

impl Location {
    pub fn new(name: impl Into<String>, kind: LocationKind) -> Self {
        Self {
            id: Id::new(),
            name: name.into(),
            kind,
            parent_id: None,
            code: None,
            notes: None,
            color: None,
            other: Map::new(),
        }
    }
}

impl Rack {
    pub const MAX_UNITS: i32 = 1000;

    pub fn new(name: impl Into<String>, ru_height: i32) -> Self {
        Self {
            id: Id::new(),
            name: name.into(),
            ru_height: ru_height.clamp(1, Self::MAX_UNITS),
            site: None,
            location_id: None,
            notes: None,
            post_type: None,
            width_in: None,
            preset_id: None,
            max_watts: None,
            max_weight_kg: None,
            depth_mm: None,
            floor_mm: None,
            order: None,
            hide_faceplate_text: None,
            other: Map::new(),
        }
    }
}

impl RackCable {
    pub fn new(a_end: PortRef, b_end: PortRef, color: impl Into<String>) -> Self {
        Self {
            id: Id::new(),
            a_end,
            b_end,
            color: color.into(),
            label: None,
            length_ft: None,
            estimated_ft: None,
            given_ft: None,
            kind: None,
            notes: None,
            status: None,
            as_is: None,
            other: Map::new(),
        }
    }

    /// Notes a length that NexMap worked out, or that there is none.
    pub fn estimate(&mut self, feet: Option<f64>) {
        (self.length_ft, self.estimated_ft, self.given_ft) = (feet, feet, None);
    }

    /// Notes a length that somebody measured or typed. It is never changed or cleared.
    pub fn give_length(&mut self, feet: Option<f64>) {
        (self.length_ft, self.estimated_ft, self.given_ft) = (feet, None, feet);
    }

    /// Whether its length is an estimate, when the file says so or says that it is not.
    pub fn is_estimated(&self) -> Option<bool> {
        let feet = self.length_ft?;
        let is = |mark: Option<f64>| mark == Some(feet);
        (is(self.estimated_ft) || is(self.given_ft)).then(|| !is(self.given_ft))
    }
}

impl CustomRule {
    pub fn new(kind: RuleKind, from_role: impl Into<String>, to_role: impl Into<String>, min: f64) -> Self {
        Self {
            id: Id::new(),
            kind,
            from_role: from_role.into(),
            to_role: to_role.into(),
            min,
            subnet: None,
            pattern: None,
            other: Map::new(),
        }
    }
}

impl Target {
    pub fn device(id: Id) -> Self {
        Self { kind: TargetKind::Device, id: Some(id), other: Map::new() }
    }

    pub fn service(id: Id) -> Self {
        Self { kind: TargetKind::Service, id: Some(id), other: Map::new() }
    }

    pub fn internet() -> Self {
        Self { kind: TargetKind::Internet, id: None, other: Map::new() }
    }

    /// The device it names, if it names one.
    pub fn device_id(&self) -> Option<&Id> {
        self.id.as_ref().filter(|_| self.kind == TargetKind::Device)
    }

    pub fn service_id(&self) -> Option<&Id> {
        self.id.as_ref().filter(|_| self.kind == TargetKind::Service)
    }
}

impl Need {
    /// Any one of these.
    pub fn new(any_of: impl IntoIterator<Item = Target>) -> Self {
        Self {
            id: Id::new(),
            any_of: any_of.into_iter().collect(),
            at_least: None,
            optional: None,
            role: None,
            notes: None,
            named: None,
            suggested: None,
            other: Map::new(),
        }
    }

    pub fn is_optional(&self) -> bool {
        self.optional == Some(true)
    }
}

impl ServicePort {
    pub fn new(port: u16, protocol: Protocol) -> Self {
        Self {
            id: Id::new(),
            port: Some(port),
            to: None,
            inside: None,
            protocol: Some(protocol),
            name: None,
            suggested: None,
            other: Map::new(),
        }
    }
}

impl Service {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            public_name: None,
            reach: None,
            through_id: None,
            pool_id: None,
            size: None,
            id: Id::new(),
            name: name.into(),
            kind: None,
            group: None,
            picture_id: None,
            runs_on: Vec::new(),
            runs_on_named: None,
            device_id: None,
            needs: Vec::new(),
            ports: Vec::new(),
            address: None,
            network: None,
            subnet_id: None,
            keepers: Vec::new(),
            data: None,
            data_on: Vec::new(),
            backup: None,
            backup_to: Vec::new(),
            start: None,
            start_order: None,
            priority: None,
            notes: None,
            version: None,
            image: None,
            project: None,
            container: None,
            status: None,
            suggested: Vec::new(),
            order: None,
            other: Map::new(),
        }
    }
}

impl Person {
    pub fn new(name: impl Into<String>, kind: PersonKind) -> Self {
        Self {
            id: Id::new(),
            name: name.into(),
            kind,
            size: None,
            role: None,
            contact: None,
            devices: Vec::new(),
            teams: Vec::new(),
            needs: Vec::new(),
            location_id: None,
            notes: None,
            order: None,
            other: Map::new(),
        }
    }
}

impl Plug {
    /// A cord from a device into a strip or a UPS, or into the wall.
    pub fn new(device_id: Id, into_id: Option<Id>) -> Self {
        Self {
            id: Id::new(),
            device_id,
            into_id,
            outlet_id: None,
            supply_id: None,
            name: None,
            other: Map::new(),
        }
    }
}

impl Purchase {
    /// Says nothing yet.
    #[allow(clippy::new_without_default)] // Each has an id of its own.
    pub fn new() -> Self {
        Self {
            id: Id::new(),
            kind: None,
            vendor: None,
            model: None,
            length_ft: None,
            color: None,
            have: None,
            spare: None,
            note: None,
            own: None,
            quantity: None,
            name: None,
            other: Map::new(),
        }
    }
}

impl Document {
    /// Whether there is anything to see on the diagram. A design that is only racks has
    /// nothing there.
    pub fn is_drawn(&self) -> bool {
        self.devices.iter().any(|d| !d.is_parked()) || self.objects.iter().any(CanvasObject::is_on_diagram)
    }

    pub fn new(name: impl Into<String>) -> Self {
        let now = now();
        Self {
            schema_version: SCHEMA_VERSION,
            min_reader: min_reader(),
            made_with: MadeHere,
            app_version: APP_VERSION.to_owned(),
            project: ProjectMeta {
                id: Id::new(),
                name: name.into(),
                created_at: now.clone(),
                updated_at: now,
                description: String::new(),
                units: "px".into(),
                logo: None,
                label_scheme: None,
                other: Map::new(),
            },
            layers: [Layer::new("Default", 0.)].into_iter().collect(),
            devices: Entities::new(),
            links: Entities::new(),
            objects: Entities::new(),
            vlans: Entities::new(),
            subnets: Entities::new(),
            racks: Entities::new(),
            rack_cables: Entities::new(),
            locations: Entities::new(),
            views: Entities::new(),
            invariants: Vec::new(),
            custom_rules: Entities::new(),
            enforced_rules: None,
            port_layouts: Entities::new(),
            join_choices: Default::default(),
            services: Entities::new(),
            people: Entities::new(),
            plugs: Entities::new(),
            floor_plans: Entities::new(),
            room_outlines: Entities::new(),
            spots: Entities::new(),
            purchases: Entities::new(),
            interfaces: Vec::new(),
            assets: Default::default(),
            custom_fields: Vec::new(),
            other: Map::new(),
        }
    }

    /// Removes devices with everything that refers to them: links, cables, spots on floor
    /// plans, the pointers of notes, and what runs on them and nowhere else, which [`Self::goes_with`] tells
    /// beforehand. The notes themselves stay.
    pub fn remove_devices(&mut self, gone: &std::collections::HashSet<Id>) {
        self.remove_running(gone, &Default::default());
        self.forget_spots(&SpotKind::Device, gone);
        self.devices.retain(|d| !gone.contains(&d.id));
        self.links.retain(|l| !gone.contains(&l.source_id) && !gone.contains(&l.target_id));
        self.rack_cables.retain(|c| !gone.contains(&c.a_end.device_id) && !gone.contains(&c.b_end.device_id));
        let pointing: Vec<Id> = self
            .objects
            .iter()
            .filter(|o| {
                matches!(&o.content, ObjectContent::Text { anchor: Some(Anchor::Device { id }), .. } if gone.contains(id))
            })
            .map(|o| o.id.clone())
            .collect();
        for id in pointing {
            self.objects.update(id.as_str(), |o| {
                if let ObjectContent::Text { anchor, .. } = &mut o.content {
                    *anchor = None;
                }
            });
        }
    }
}
