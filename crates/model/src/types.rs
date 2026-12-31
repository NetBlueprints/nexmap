//! The document model, matching the `.nexmap` format. docs/FORMAT.md names what each version added.
//!
//! Every entity keeps fields it does not recognise in `other`, so a file written
//! by a newer build survives being opened and saved here. Before adding, renaming or
//! changing a field, read docs/FORMAT.md: files of every released version must go on
//! opening.

use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{Entities, Entity, EntityMut, Id, MadeHere};

/// Unrecognised fields, written back exactly as they were read.
pub type Other = Map<String, Value>;

macro_rules! entity {
    ($($ty:ty),* $(,)?) => {$(
        impl Entity for $ty {
            fn id(&self) -> &Id { &self.id }
        }
        impl EntityMut for $ty {
            fn set_id(&mut self, id: Id) { self.id = id; }
        }
    )*};
}
entity!(
    Layer,
    Device,
    Link,
    Vlan,
    Subnet,
    View,
    Location,
    Rack,
    RackCable,
    CustomRule,
    PortLayout,
    Service,
    Person,
    Plug,
    Purchase,
    FloorPlan,
    RoomOutline,
    Spot,
);

/// Declares a closed set of words that tolerates words it does not know, so
/// opening and saving a newer file keeps them.
macro_rules! vocabulary {
    ($(#[$meta:meta])* $name:ident { $($(#[$about:meta])* $variant:ident = $text:literal),* $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(from = "String", into = "String")]
        pub enum $name {
            $($(#[$about])* $variant,)*
            /// A value this version does not know, kept as written.
            Other(Box<str>),
        }

        impl $name {
            /// Every known value, in display order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),*];

            pub fn as_str(&self) -> &str {
                match self {
                    $(Self::$variant => $text,)*
                    Self::Other(text) => text,
                }
            }
        }

        impl From<&str> for $name {
            fn from(text: &str) -> Self {
                match text {
                    $($text => Self::$variant,)*
                    _ => Self::Other(text.into()),
                }
            }
        }

        impl From<String> for $name {
            fn from(text: String) -> Self { Self::from(text.as_str()) }
        }

        impl From<$name> for String {
            fn from(value: $name) -> Self { value.as_str().to_owned() }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

vocabulary! {
    /// What a device is. Order is the library's display order.
    DeviceType {
        Router = "router",
        Switch = "switch",
        Firewall = "firewall",
        AccessPoint = "access-point",
        WirelessController = "wireless-controller",
        Server = "server",
        Storage = "storage",
        LoadBalancer = "load-balancer",
        EndUser = "end-user",
        Printer = "printer",
        Iot = "iot",
        Isp = "isp",
        Cloud = "cloud",
        Vm = "vm",
        Container = "container",
        Rack = "rack",
        PatchPanel = "patch-panel",
        Ups = "ups",
        Camera = "camera",
        Laptop = "laptop",
        IpPhone = "ip-phone",
        Mobile = "mobile",
        Modem = "modem",
        Nas = "nas",
        Vpc = "vpc",
        CloudSubnet = "cloud-subnet",
        InternetGateway = "internet-gateway",
        NatGateway = "nat-gateway",
        RouteTable = "route-table",
        SecurityGroup = "security-group",
        VpnGateway = "vpn-gateway",
        Kubernetes = "k8s",
        ManagedDb = "managed-db",
        ObjectStorage = "object-storage",
        SdwanEdge = "sdwan-edge",
        CellularRouter = "cellular-router",
        MediaConverter = "media-converter",
        PoeInjector = "poe-injector",
        NetworkTap = "network-tap",
        KvmSwitch = "kvm-switch",
        TimeServer = "time-server",
        PhoneSystem = "phone-system",
        SatelliteTerminal = "satellite-terminal",
        MicrowaveLink = "microwave-link",
        BaseStation = "base-station",
        Dslam = "dslam",
        Olt = "olt",
        Ont = "ont",
        OpticalMux = "optical-mux",
        IntrusionDetection = "ids",
        AccessControl = "nac",
        WebFirewall = "waf",
        Proxy = "proxy",
        PointOfSale = "pos",
        DigitalSign = "digital-sign",
        Tv = "tv",
        ConferenceUnit = "conference-unit",
        Projector = "projector",
        SetTopBox = "set-top-box",
        MediaPlayer = "media-player",
        Speaker = "speaker",
        VideoRecorder = "video-recorder",
        Plc = "plc",
        Machine = "machine",
        IotGateway = "iot-gateway",
        Sensor = "sensor",
        Meter = "meter",
        EvCharger = "ev-charger",
        DoorController = "door-controller",
        Intercom = "intercom",
        SmartSpeaker = "smart-speaker",
        Thermostat = "thermostat",
        Doorbell = "doorbell",
        Light = "light",
        GameConsole = "game-console",
        Wearable = "wearable",
        Appliance = "appliance",
        WebApp = "web-app",
        ApiGateway = "api-gateway",
        Serverless = "serverless",
        Queue = "queue",
        MessageBroker = "message-broker",
        Cache = "cache",
        Cdn = "cdn",
        Dns = "dns",
        Identity = "identity",
        SecretStore = "secret-store",
        Monitoring = "monitoring",
        MailServer = "mail-server",
        Repository = "repository",
        Generic = "generic",
    }
}

vocabulary! { Face { Front = "front", Rear = "rear" } }
vocabulary! { Mount { Rack = "rack", Rail = "rail" } }
vocabulary! { Bay { Full = "full", Left = "left", Right = "right" } }
vocabulary! { RackAccessory { CableManager = "cable-manager", None = "none" } }
vocabulary! {
    /// Where a person says a device belongs. Absent means that it is worked out. Versions
    /// before 0.4.0 keep `both`, and work it out instead.
    TopologyRole { Logical = "logical", PhysicalOnly = "physical-only", Both = "both" }
}
vocabulary! { Airflow { FrontToRear = "front-to-rear", RearToFront = "rear-to-front", Side = "side" } }
vocabulary! { PowerFeed { A = "A", B = "B", Both = "AB" } }
vocabulary! {
    Lifecycle {
        Planned = "planned",
        Active = "active",
        Maintenance = "maintenance",
        Decommissioned = "decommissioned",
    }
}
vocabulary! {
    /// What a cable is.
    CableKind {
        Cat5e = "cat5e",
        Cat6 = "cat6",
        Cat6a = "cat6a",
        Cat8 = "cat8",
        Om3 = "om3",
        Om4 = "om4",
        Om5 = "om5",
        Os2 = "os2",
        Dac = "dac",
        Aoc = "aoc",
        Breakout = "breakout",
        Stacking = "stacking",
        Power = "power",
        Console = "console",
        Coax = "coax",
        Usb = "usb",
        Phone = "phone",
    }
}
vocabulary! {
    /// What a part of a device is. Each brings ports of its own, or none.
    PartKind {
        /// Ports that are built in.
        Ports = "ports",
        Supply = "supply",
        NetworkCard = "network-card",
        StorageAdapter = "storage-adapter",
        Management = "management",
        Console = "console",
        Usb = "usb",
        Stacking = "stacking",
        Uplinks = "uplinks",
        LineCard = "line-card",
        Fans = "fans",
    }
}
vocabulary! {
    /// How many of its supplies a device can lose and go on.
    Redundancy { None = "none", OneSpare = "n+1", Double = "n+n" }
}
vocabulary! { LinkMode { Access = "access", Trunk = "trunk" } }
vocabulary! { Arrow { None = "none", End = "end", Both = "both" } }
vocabulary! { LineStyle { Solid = "solid", Dashed = "dashed" } }
vocabulary! { Routing { Straight = "straight", Orthogonal = "orthogonal", Curved = "curved" } }
vocabulary! { Projection { Flat = "flat", Iso = "iso", Blueprint = "blueprint" } }
vocabulary! {
    /// How a rack is built, and so whether it stands on the floor or hangs on a wall.
    PostType {
        TwoPost = "two-post",
        FourPost = "four-post",
        /// Four posts with no sides or doors.
        OpenFrame = "open-frame",
        /// A cabinet screwed to a wall. Its back cannot be reached.
        Wall = "wall",
        /// A wall cabinet hinged at its back plate, which swings out to show its rear.
        WallSwing = "wall-swing",
        /// A bare frame on a wall.
        WallOpen = "wall-open",
        /// Two rails on a wall that hold gear flat against it. The fronts point up, and the
        /// units count outwards from the wall.
        BracketUp = "wall-bracket-up",
        /// The same with the fronts pointing down, or to one side, seen from the room.
        BracketDown = "wall-bracket-down",
        BracketLeft = "wall-bracket-left",
        BracketRight = "wall-bracket-right",
    }
}
vocabulary! {
    LocationKind { Site = "site", Building = "building", Floor = "floor", Room = "room", Row = "row" }
}
vocabulary! {
    RuleKind {
        Connectivity = "connectivity",
        Isolation = "isolation",
        Placement = "placement",
        Count = "count",
        Naming = "naming",
    }
}
vocabulary! {
    /// What a service runs on or needs, and what a person uses.
    TargetKind {
        Device = "device",
        Service = "service",
        /// Anything outside.
        Internet = "internet",
    }
}
vocabulary! {
    /// What stands at a spot of a floor plan.
    SpotKind { Device = "device", Rack = "rack" }
}
vocabulary! { Protocol { Tcp = "tcp", Udp = "udp" } }
vocabulary! {
    /// What a thing inside a machine is.
    HardwareKind {
        Processor = "cpu", Memory = "memory", Disk = "disk", Graphics = "gpu", Network = "network",
        Board = "board",
    }
}
vocabulary! {
    /// From where a service can be reached.
    Reach { Open = "open", Inside = "inside" }
}
vocabulary! {
    /// What a network may reach.
    ReachKind { Internet = "internet", Vlan = "vlan", Subnet = "subnet" }
}
vocabulary! {
    /// When something is started again after a power cut, as far as somebody has a wish. It never
    /// comes before what it needs.
    StartOrder { First = "first", Soon = "soon", Later = "later" }
}
vocabulary! { PersonKind { Person = "person", Team = "team" } }
vocabulary! { Mark { Bold = "bold", Italic = "italic", Code = "code" } }
vocabulary! { Align { Left = "left", Center = "center", Right = "right" } }
vocabulary! { Dash { Dotted = "dotted", Dashed = "dashed", Solid = "solid" } }
vocabulary! { ShapeKind { Rect = "rect", Ellipse = "ellipse" } }

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn center(&self) -> Point {
        Point { x: self.x + self.width / 2., y: self.y + self.height / 2. }
    }

    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.y >= self.y && p.x <= self.x + self.width && p.y <= self.y + self.height
    }

    pub fn intersects(&self, other: &Rect) -> bool {
        self.x <= other.x + other.width
            && other.x <= self.x + self.width
            && self.y <= other.y + other.height
            && other.y <= self.y + self.height
    }

    pub fn union(&self, other: &Rect) -> Rect {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Rect {
            x,
            y,
            width: (self.x + self.width).max(other.x + other.width) - x,
            height: (self.y + self.height).max(other.y + other.height) - y,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub id: Id,
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub order: f64,
    #[serde(flatten)]
    pub other: Other,
}

/// A port on a device. It lives inside the device, so deleting the device cannot
/// leave a port behind.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Interface {
    pub id: Id,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<String>,
    /// Access or native VLAN, 1 to 4094.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vlan: Option<u16>,
    /// Absent means front.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<Face>,
    /// The other face of a patch-panel pass-through on the same device. Only
    /// meaningful when both ports name each other; ignore it otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub through_to: Option<Id>,
    /// An address, optionally with a prefix length.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// The module in it, by its key or in somebody's words. Since format 10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
    /// The part of the device it belongs to. Since format 10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_id: Option<Id>,
    /// The VLANs that go through it with their tags, besides the one it is in. Since format 13.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tagged_vlans: Vec<u16>,
    #[serde(flatten)]
    pub other: Other,
}

/// A part of a device, such as a power supply, a card or a block of ports: it has a place
/// on one side, and goes in and out as one thing with the ports that name it. Since
/// format 10.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevicePart {
    pub id: Id,
    pub kind: PartKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Absent means front.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<Face>,
    /// Its left and top edge, in millimetres from the top left corner of that side as one
    /// looks at it. Absent means wherever there is room.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    /// Rows its ports stand in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<u8>,
    /// How its ports are named, such as `Gi1/0/{n}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    /// What a supply can give.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watts: Option<f64>,
    /// The feed a supply's cord goes to. Absent means that it is worked out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feed: Option<PowerFeed>,
    /// The part is out, and a blank covers its place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empty: Option<bool>,
    /// Whether it can be changed while the device runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hot_swap: Option<bool>,
    #[serde(flatten)]
    pub other: Other,
}

impl DevicePart {
    pub fn is_empty(&self) -> bool {
        self.empty == Some(true)
    }
}

/// A processor, memory, a disk or anything else inside a machine. Since format 13.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hardware {
    pub id: Id,
    pub kind: HardwareKind,
    /// Which one it is, in somebody's words.
    #[serde(default)]
    pub name: String,
    /// How many there are. Absent means one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    /// How much each holds, such as `12 TB`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(flatten)]
    pub other: Other,
}

/// Disks that are used as one, for services that keep data on them. Since format 13.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pool {
    pub id: Id,
    pub name: String,
    /// How it stands the loss of a disk, such as `RAID 5` or `mirror`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<String>,
    /// How much fits on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(flatten)]
    pub other: Other,
}

/// A Wi-Fi network. Since format 13.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wifi {
    pub id: Id,
    /// The name that is shown to who looks for one.
    pub name: String,
    /// The number of the VLAN that who joins it is in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vlan: Option<i64>,
    /// Those on it do not see each other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guests: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(flatten)]
    pub other: Other,
}

/// One thing that a network may reach. Since format 13.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MayReach {
    pub id: Id,
    pub kind: ReachKind,
    /// The VLAN or the subnet. The internet has none, and one that is not in the design is
    /// passed over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_id: Option<Id>,
    /// Not all of it, but only this, in somebody's words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only: Option<String>,
    #[serde(flatten)]
    pub other: Other,
}

/// The ports and parts of a device, kept under a name to give to others. Since format 10.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortLayout {
    pub id: Id,
    pub name: String,
    /// The type of device it was made for.
    #[serde(rename = "type")]
    pub device_type: DeviceType,
    /// The height it was made for, in rack units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ru_span: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redundancy: Option<Redundancy>,
    #[serde(default)]
    pub parts: Vec<DevicePart>,
    #[serde(default)]
    pub interfaces: Vec<Interface>,
    #[serde(flatten)]
    pub other: Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: Id,
    /// Always `"device"`; kept because the file format carries it.
    pub kind: DeviceKind,
    #[serde(rename = "type")]
    pub device_type: DeviceType,
    /// Which of its type's looks it has. Absent means the usual one, and so does a
    /// word this version does not know, which is kept.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "word")]
    pub look: Option<String>,
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub layer_id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vendor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// Free-text location from older files. See `location_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub management_ip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// Untrusted HTML from a file. Never render it without sanitising it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description_html: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_scale: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rack_id: Option<Id>,
    /// Lowest rack unit occupied, counting from 1 at the bottom.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ru: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ru_span: Option<i32>,
    /// Absent means rack. A rail mount takes no rack units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mount: Option<Mount>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<Face>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bay: Option<Bay>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watts: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight_kg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rack_accessory: Option<RackAccessory>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topology_role: Option<TopologyRole>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub airflow: Option<Airflow>,
    /// Absent means feed A.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power_feed: Option<PowerFeed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rated_amps: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rated_volts: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rated_phases: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rated_watts: Option<f64>,
    /// What the battery of a UPS holds, in watt-hours. Absent means an estimate from its
    /// size. Since format 12.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battery_wh: Option<f64>,
    /// Absent means active.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Lifecycle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// `YYYY-MM-DD`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warranty_expiry: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<Id>,
    /// What it is built of. Empty for a device whose ports are drawn where such devices
    /// usually have them. Since format 10.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<DevicePart>,
    /// How many supplies it can lose. Since format 10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redundancy: Option<Redundancy>,
    /// What it is called in the network, such as `vault.lan`. Since format 13.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hostname: Option<String>,
    /// What it runs, with the version, such as `OPNsense 26.7`. Since format 13.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    /// What is inside it and has no place on its front or back. Since format 13.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hardware: Vec<Hardware>,
    /// Where it keeps data. Since format 13.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pools: Vec<Pool>,
    /// The Wi-Fi networks it gives. Since format 13.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wifi: Vec<Wifi>,
    #[serde(default)]
    pub interfaces: Vec<Interface>,
    #[serde(flatten)]
    pub other: Other,
}

impl Device {
    pub fn part(&self, id: &str) -> Option<&DevicePart> {
        self.parts.iter().find(|p| p.id.as_str() == id)
    }

    /// How many of its ports are in use, and how many there are, as people count them: the back
    /// of a panel port is no port of its own.
    pub fn count_ports(&self, is_used: impl Fn(&Interface) -> bool) -> (usize, usize) {
        let by_id: HashMap<&Id, &Interface> = self.interfaces.iter().map(|p| (&p.id, p)).collect();
        let partner = |p: &Interface| {
            let other = by_id.get(p.through_to.as_ref()?)?;
            (other.id != p.id && other.through_to.as_ref() == Some(&p.id)).then_some(*other)
        };
        let is_back = |p: &Interface| {
            p.side == Some(Face::Rear) && partner(p).is_some_and(|front| front.side != Some(Face::Rear))
        };
        let own = self.interfaces.iter().filter(|p| !is_back(p));
        own.fold((0, 0), |(used, all), p| {
            (used + usize::from(is_used(p) || partner(p).is_some_and(&is_used)), all + 1)
        })
    }

    /// The ports of one part, in their order.
    pub fn ports_of<'a>(&'a self, part: &'a Id) -> impl Iterator<Item = &'a Interface> {
        self.interfaces.iter().filter(move |p| p.part_id.as_ref() == Some(part))
    }

    pub fn bounds(&self) -> Rect {
        Rect { x: self.x, y: self.y, width: self.width, height: self.height }
    }

    pub fn is_locked(&self) -> bool {
        self.locked.unwrap_or(false)
    }

    pub fn interface(&self, id: &str) -> Option<&Interface> {
        self.interfaces.iter().find(|i| i.id.as_str() == id)
    }
}

/// Reads text, and anything else as nothing: how a device is drawn is no reason to
/// refuse it.
fn word<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Option<String>, D::Error> {
    let value = Value::deserialize(from)?;
    Ok(value.as_str().filter(|text| !text.is_empty() && text.len() <= 64).map(str::to_owned))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceKind {
    #[default]
    #[serde(rename = "device")]
    Device,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkKind {
    #[default]
    #[serde(rename = "link")]
    Link,
}

/// A logical connection between two devices. Physical cables are [`RackCable`]s.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub id: Id,
    pub kind: LinkKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub source_id: Id,
    pub target_id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_iface_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_iface_id: Option<Id>,
    /// Port label. Follows the assigned port's name, and stands alone without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_interface: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_interface: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bandwidth: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<LinkMode>,
    /// Guessed from reachability, such as an ARP table, not from cabling.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inferred: Option<bool>,
    pub layer_id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waypoints: Option<Vec<Point>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrow: Option<Arrow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<LineStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routing: Option<Routing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split_vlans: Option<bool>,
    /// 0 at the source, 1 at the target. Absent means wherever it is clear.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_at: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vlan: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_vlan: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lacp: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub circuit_id: Option<String>,
    /// It gives power to what is at its other end. Since format 13.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poe: Option<bool>,
    /// How fast a line from outside brings, and how fast it takes, where the two differ. Since
    /// format 13.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_down: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_up: Option<String>,
    /// Somebody chose to join two ports that take something in between without it. Since
    /// format 10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_is: Option<bool>,
    #[serde(flatten)]
    pub other: Other,
}

impl Link {
    pub fn touches(&self, device: &Id) -> bool {
        self.source_id == *device || self.target_id == *device
    }

    /// The device at the other end from `device`, if the link touches it.
    pub fn far_end(&self, device: &Id) -> Option<&Id> {
        if self.source_id == *device {
            Some(&self.target_id)
        } else if self.target_id == *device {
            Some(&self.source_id)
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Span {
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<Mark>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Block {
    Heading {
        spans: Vec<Span>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        align: Option<Align>,
    },
    Subheading {
        spans: Vec<Span>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        align: Option<Align>,
    },
    Paragraph {
        spans: Vec<Span>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        align: Option<Align>,
    },
    Bullets {
        items: Vec<Vec<Span>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        align: Option<Align>,
    },
    Numbers {
        items: Vec<Vec<Span>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        align: Option<Align>,
    },
    Code {
        text: String,
    },
}

/// What a note points at. A dangling device id draws no pointer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Anchor {
    Device { id: Id },
    Point { x: f64, y: f64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Leader {
    pub color: String,
    pub dash: Dash,
    pub width: f64,
}

/// A note, zone or picture: the fields they share, and what makes each its own.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(try_from = "Other")]
pub struct CanvasObject {
    pub id: Id,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub layer_id: Id,
    pub z: Option<f64>,
    pub locked: Option<bool>,
    pub group_id: Option<Id>,
    pub content: ObjectContent,
    pub other: Other,
}
entity!(CanvasObject);

impl Device {
    /// Whether it has no place on the diagram. Gear made in the rack designer waits far
    /// off it until someone puts it there.
    pub fn is_parked(&self) -> bool {
        self.x <= -9000. && self.y <= -9000.
    }
}

impl CanvasObject {
    /// Whether it belongs on the diagram, rather than on a rack's own drawing or to a
    /// newer version.
    pub fn is_on_diagram(&self) -> bool {
        !matches!(
            self.content,
            ObjectContent::Text { rack_scope: Some(_), .. } | ObjectContent::Unknown { .. }
        )
    }

    pub fn bounds(&self) -> Rect {
        Rect { x: self.x, y: self.y, width: self.width, height: self.height }
    }
}

/// The shared fields as they are written.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ObjectBase {
    id: Id,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    layer_id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    z: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    locked: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    group_id: Option<Id>,
    #[serde(flatten)]
    rest: Other,
}

// Written by hand because serde cannot say which fields a flattened tagged enum
// used. Derived code would leave a copy of a note's text among the unrecognised
// fields, and saving would then write both, with the stale one last.
impl TryFrom<Other> for CanvasObject {
    type Error = serde_json::Error;

    fn try_from(fields: Other) -> Result<Self, Self::Error> {
        let base: ObjectBase = serde_json::from_value(Value::Object(fields))?;
        let mut other = base.rest;
        let kind = other.get("kind").and_then(Value::as_str).unwrap_or_default().to_owned();
        let content = match ObjectContent::fields(&kind) {
            Some(known) => {
                let mut own = Other::new();
                for name in known.iter().copied().chain(["kind"]) {
                    if let Some(value) = other.shift_remove(name) {
                        own.insert(name.to_owned(), value);
                    }
                }
                serde_json::from_value(Value::Object(own))?
            }
            None => {
                other.shift_remove("kind");
                ObjectContent::Unknown { kind }
            }
        };
        Ok(Self {
            id: base.id,
            x: base.x,
            y: base.y,
            width: base.width,
            height: base.height,
            layer_id: base.layer_id,
            z: base.z,
            locked: base.locked,
            group_id: base.group_id,
            content,
            other,
        })
    }
}

impl Serialize for CanvasObject {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::Error;
        let content = match &self.content {
            ObjectContent::Unknown { kind } => {
                Other::from_iter([("kind".to_owned(), Value::String(kind.clone()))])
            }
            known => match serde_json::to_value(known).map_err(S::Error::custom)? {
                Value::Object(fields) => fields,
                _ => return Err(S::Error::custom("an object's content must be a set of fields")),
            },
        };
        // What the object says about itself wins over anything unrecognised.
        let mut rest = self.other.clone();
        rest.extend(content);
        ObjectBase {
            id: self.id.clone(),
            x: self.x,
            y: self.y,
            width: self.width,
            height: self.height,
            layer_id: self.layer_id.clone(),
            z: self.z,
            locked: self.locked,
            group_id: self.group_id.clone(),
            rest,
        }
        .serialize(serializer)
    }
}

impl ObjectContent {
    /// The fields that belong to a kind of object, or `None` for an unknown kind.
    fn fields(kind: &str) -> Option<&'static [&'static str]> {
        match kind {
            "text" => Some(&["blocks", "fontSize", "color", "anchor", "leader", "rackScope", "role"]),
            "shape" => Some(&["shape", "label", "fill", "stroke"]),
            "image" => Some(&["href", "opacity"]),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ObjectContent {
    #[serde(rename_all = "camelCase")]
    Text {
        blocks: Vec<Block>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        font_size: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        anchor: Option<Anchor>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        leader: Option<Leader>,
        /// Belongs to this rack's elevation instead of the diagram.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rack_scope: Option<Id>,
        /// `title-block` or `legend` for a generated block.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        role: Option<String>,
    },
    Shape {
        shape: ShapeKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<String>,
    },
    Image {
        /// Always an embedded `data:image/` URI, so nothing is ever fetched.
        href: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        opacity: Option<f64>,
    },
    /// Something a newer version made. It is not drawn, but is kept: its fields
    /// are in the object's `other`.
    #[serde(skip)]
    Unknown { kind: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Vlan {
    pub id: Id,
    /// 802.1Q number. Out-of-range values are kept so validation can report them.
    pub vlan_id: i64,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// What it may reach. Empty means nothing, and absent that nobody has said. Since format 13.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub may_reach: Option<Vec<MayReach>>,
    #[serde(flatten)]
    pub other: Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subnet {
    pub id: Id,
    /// Empty for a network of which only the name is known, as of a line or a VPN.
    pub cidr: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gateway: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vlan_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// What it may reach. Empty means nothing, and absent that nobody has said. Since format 13.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub may_reach: Option<Vec<MayReach>>,
    #[serde(flatten)]
    pub other: Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    pub tx: f64,
    pub ty: f64,
    pub scale: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub id: Id,
    pub name: String,
    #[serde(default)]
    pub hidden_layers: Vec<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<Camera>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projection: Option<Projection>,
    #[serde(flatten)]
    pub other: Other,
}

/// A place: site, building, floor, room or row. Full paths are always derived
/// by walking `parent_id`, never stored.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Location {
    pub id: Id,
    pub name: String,
    pub kind: LocationKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// The colour of its area in the rack designer, and of what is in it. Since format 9.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(flatten)]
    pub other: Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rack {
    pub id: Id,
    pub name: String,
    pub ru_height: i32,
    /// Free-text site from older files. See `location_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post_type: Option<PostType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width_in: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_watts: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_weight_kg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth_mm: Option<f64>,
    /// How far the lowest edge of a rack on a wall is above the floor. Since format 9.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub floor_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hide_faceplate_text: Option<bool>,
    #[serde(flatten)]
    pub other: Other,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortRef {
    pub device_id: Id,
    pub iface_id: Id,
}

/// A physical patch cable between two ports.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RackCable {
    pub id: Id,
    pub a_end: PortRef,
    pub b_end: PortRef,
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_ft: Option<f64>,
    /// The length that NexMap estimated, or the one that somebody gave. Either counts only while
    /// `length_ft` still says the same: an older version may change that and leaves these as they
    /// are. A length with neither is from before, and nobody knows. Since format 14.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimated_ft: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub given_ft: Option<f64>,
    /// What it is, when somebody has said so. Otherwise its ends tell. Since format 10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<CableKind>,
    /// What somebody says about the cable itself. Since format 15.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// Whether it is there or still to come. Absent, one that hangs on something planned is still
    /// to come. Since format 15.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Lifecycle>,
    /// Somebody chose to join two ports that take something in between without it. Since
    /// format 10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_is: Option<bool>,
    #[serde(flatten)]
    pub other: Other,
}

/// Something a service or a person hangs on. One whose id is not in the design is kept and
/// passed over. Since format 12.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Target {
    pub kind: TargetKind,
    /// The device or the service. The internet has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Id>,
    #[serde(flatten)]
    pub other: Other,
}

/// What a service or a person cannot do without, or does better with. Any one of `any_of`
/// will do, such as either of two name servers. Since format 12.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Need {
    pub id: Id,
    /// Empty while nobody has said what fills it; `role` then says what is missing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub any_of: Vec<Target>,
    /// How many of them it takes. Absent means one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_least: Option<u32>,
    /// It goes on without, with less.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optional: Option<bool>,
    /// What it is for, as a kind of service, such as `database`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// What somebody's table calls it, while nobody has said what that is. It counts only while
    /// `any_of` is empty: see [`Need::open_name`]. Since format 15.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub named: Option<String>,
    /// NexMap filled it in, and nobody has said yet that it is right.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested: Option<bool>,
    #[serde(flatten)]
    pub other: Other,
}

/// A port that a service answers on. Since format 12.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServicePort {
    pub id: Id,
    /// What others connect to, 1 to 65535.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// The last of a range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<u16>,
    /// The port within its container, when that is another.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inside: Option<u16>,
    /// Absent means TCP.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol: Option<Protocol>,
    /// What it is for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested: Option<bool>,
    #[serde(flatten)]
    pub other: Other,
}

/// Something that runs: a program, a container, a virtual machine, or something on the
/// internet that the design hangs on. Services nest by `runs_on`. Since format 12.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Service {
    pub id: Id,
    pub name: String,
    /// What it is, as a word of the catalogue. Absent for one's own, and a word that is not
    /// in the catalogue is kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The group of a service of one's own, for its symbol.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// A picture of the person's own, among [`Document::assets`]. One that is not there, or
    /// is damaged, is as if there were none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture_id: Option<Id>,
    /// Where it runs. Any after the first are where it moves to when that is gone. Empty
    /// while nobody has said.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runs_on: Vec<Target>,
    /// What somebody's table says it runs on, while nobody has said what that is. It counts only
    /// while `runs_on` is empty: see [`Service::open_place`]. Since format 15.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runs_on_named: Option<String>,
    /// The device on the diagram that is this very thing, such as a virtual machine that is
    /// drawn there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<Need>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ports: Vec<ServicePort>,
    /// How people reach it: a name, an address or a link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// The name people type, where `address` is a number. Since format 13.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_name: Option<String>,
    /// From where it can be reached. Absent means that nobody has said. Since format 13.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reach: Option<Reach>,
    /// The service that lets others in to it, such as a proxy. Since format 13.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub through_id: Option<Id>,
    /// The pool of its machine that a share or a store of data is on, and how large it is.
    /// Since format 13.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pool_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    /// The network it is in, in somebody's words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subnet_id: Option<Id>,
    /// The people who look after it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keepers: Vec<Id>,
    /// Where its data is, in words, and on what.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub data_on: Vec<Target>,
    /// Where it is backed up to, in words, and on what.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub backup_to: Vec<Target>,
    /// How to start it again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    /// When, among the others. Absent means that nobody has said. Since format 15.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_order: Option<StartOrder>,
    /// How much it matters, in the words of somebody's table. Nothing is worked out from it.
    /// Since format 15.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The container image it is made from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// The project of the Compose file it came from, and the name of its container, as that file
    /// says them. They tell apart two of one name. Since format 14.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
    /// Absent means active.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Lifecycle>,
    /// Fields that NexMap filled in and nobody has said yet are right, by their names in
    /// the file. Needs and ports say it themselves.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suggested: Vec<String>,
    /// Its place among those beside it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<f64>,
    #[serde(flatten)]
    pub other: Other,
}

/// Somebody who uses what runs, or looks after it: a person or a team. Since format 12.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub id: Id,
    pub name: String,
    pub kind: PersonKind,
    /// How many are in a team.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u32>,
    /// What they do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// How to reach them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<String>,
    /// The devices they are at. Any one of them will do.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub devices: Vec<Id>,
    /// The teams they are in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub teams: Vec<Id>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<Need>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<f64>,
    #[serde(flatten)]
    pub other: Other,
}

/// A cord of a device outside a rack, and what it is plugged into. One for each cord, so a
/// device with two supplies has two. A device without any is in a socket in the wall. Since
/// format 12.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plug {
    pub id: Id,
    pub device_id: Id,
    /// The strip or the UPS. Absent means a socket in the wall.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub into_id: Option<Id>,
    /// The outlet of the strip or the UPS.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outlet_id: Option<Id>,
    /// The supply that the cord goes to, for a device that says what it is built of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supply_id: Option<Id>,
    /// Which socket or circuit, in somebody's words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(flatten)]
    pub other: Other,
}

/// What somebody said of one line of the list of what to buy: what lies in stock, how many are
/// wanted beyond what the design takes, or the whole line where the design cannot know it. The
/// design changes under it, so a line is found by what is on it. Since format 15.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Purchase {
    pub id: Id,
    /// "Switch", "Module" or "Cable", as the list says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vendor: Option<String>,
    /// The model, or what the list calls it where nobody has said one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_ft: Option<f64>,
    /// The word for the colour of a cable, such as "Blue".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// How many are in stock, and how many to have over. Feet for cable that is bought by its length.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub have: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spare: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// A line that somebody added, with how many and what.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quantity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(flatten)]
    pub other: Other,
}

/// The plan of one floor. It has units of its own, with x to the right and y down, and all
/// that is on it is placed in them. The picture is laid under them, so another one can take
/// its place while everything stays where it is. Since format 14.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FloorPlan {
    pub id: Id,
    /// The floor it is of. Absent, or not in the design, when nobody has said or it is gone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location_id: Option<Id>,
    /// How large the sheet is, from the corner at 0, 0.
    pub width: f64,
    pub height: f64,
    /// Absent means that nobody has said how large anything is, so no lengths are shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metres_per_unit: Option<f64>,
    /// Where north is, in degrees clockwise from the top of the sheet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub north: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<PlanPicture>,
    /// Its place among the others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<f64>,
    #[serde(flatten)]
    pub other: Other,
}

/// How a picture lies on a floor plan. A point `u, v` of the picture, in its own pixels, is
/// first made larger by `scale`, then turned, then moved to `x, y`. Only what is on the sheet is
/// shown of it, so a sheet of part of a page is smaller than its picture.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanPicture {
    /// An entry of [`Document::assets`], of whatever kind.
    pub picture_id: Id,
    /// Where its top left corner is.
    pub x: f64,
    pub y: f64,
    /// Units of the plan to one of the picture.
    pub scale: f64,
    /// Degrees clockwise, about that corner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<f64>,
    /// How strongly it shows through, from 0 to 1. Absent when nobody has said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strength: Option<f64>,
    /// It took the place of one with another shape, and nobody has lined it up yet or said that it
    /// lies right.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unsure: Option<bool>,
    #[serde(flatten)]
    pub other: Other,
}

/// Where a room is on a floor plan. The room is a [`Location`], and goes on without its
/// outline. It may have several. Since format 14.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomOutline {
    pub id: Id,
    pub floor_plan_id: Id,
    /// Absent, or not in the design, when it is not said which room this is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location_id: Option<Id>,
    /// At least three. The last is joined to the first.
    pub corners: Vec<Point>,
    #[serde(flatten)]
    pub other: Other,
}

/// Where a device or a rack stands on a floor plan. It is the thing itself, not a copy, and
/// it has one spot at most. This has nothing to do with its place on the diagram. Since
/// format 14.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Spot {
    pub id: Id,
    pub floor_plan_id: Id,
    pub what: SpotThing,
    /// The middle of it.
    pub x: f64,
    pub y: f64,
    /// Which way its front looks: 0 is down the sheet, and more is clockwise from there.
    /// Absent means that nobody said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<f64>,
    #[serde(flatten)]
    pub other: Other,
}

/// What stands at a [`Spot`]. A kind this version does not know is kept and passed over,
/// and so is an id that is not in the design.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpotThing {
    pub kind: SpotKind,
    pub id: Id,
    #[serde(flatten)]
    pub other: Other,
}

/// A rule the author wrote. Unknown kinds are kept and reported as not checked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomRule {
    pub id: Id,
    pub kind: RuleKind,
    pub from_role: String,
    pub to_role: String,
    pub min: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subnet: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    #[serde(flatten)]
    pub other: Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectMeta {
    pub id: Id,
    pub name: String,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "px")]
    pub units: String,
    /// Since format 11.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<Logo>,
    /// The pattern that cables were last numbered by, such as `{panel}-{port}`. Since format 15.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_scheme: Option<String>,
    #[serde(flatten)]
    pub other: Other,
}

/// Which pictures among [`Document::assets`] are the project's logo.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Logo {
    /// The one for paper and other light backgrounds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dark: Option<Id>,
    /// Whose logo it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub organisation: Option<String>,
    #[serde(flatten)]
    pub other: Other,
}

fn px() -> String {
    "px".into()
}

/// A whole project. Cloning is cheap: collections share their storage.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// The format it is written in: [`SCHEMA_VERSION`](crate::SCHEMA_VERSION), or a
    /// newer one that the file came in.
    pub schema_version: u32,
    /// The oldest format whose readers may open it, when that is not the one above.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_reader: Option<u32>,
    #[serde(default)]
    pub made_with: MadeHere,
    /// The version that writes it, so always this one.
    pub app_version: String,
    pub project: ProjectMeta,
    pub layers: Entities<Layer>,
    pub devices: Entities<Device>,
    pub links: Entities<Link>,
    pub objects: Entities<CanvasObject>,
    pub vlans: Entities<Vlan>,
    pub subnets: Entities<Subnet>,
    pub racks: Entities<Rack>,
    pub rack_cables: Entities<RackCable>,
    pub locations: Entities<Location>,
    pub views: Entities<View>,
    /// Built-in rules the design declares, by id.
    pub invariants: Vec<String>,
    pub custom_rules: Entities<CustomRule>,
    /// Declared rules whose breaking edits are taken back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enforced_rules: Option<Vec<String>>,
    /// Ports and parts kept to give to other devices. Since format 10.
    #[serde(default, skip_serializing_if = "Entities::is_empty")]
    pub port_layouts: Entities<PortLayout>,
    /// What to put between two kinds of port without asking again: the way, by the case.
    /// Since format 10.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub join_choices: BTreeMap<String, String>,
    /// What runs on the devices, or is needed from outside. Since format 12.
    #[serde(default, skip_serializing_if = "Entities::is_empty")]
    pub services: Entities<Service>,
    /// Who uses it and who looks after it. Since format 12.
    #[serde(default, skip_serializing_if = "Entities::is_empty")]
    pub people: Entities<Person>,
    /// What gear outside racks is plugged into. Since format 12.
    #[serde(default, skip_serializing_if = "Entities::is_empty")]
    pub plugs: Entities<Plug>,
    /// Plans of floors. Since format 14.
    #[serde(default, skip_serializing_if = "Entities::is_empty")]
    pub floor_plans: Entities<FloorPlan>,
    /// Where the rooms are on them. Since format 14.
    #[serde(default, skip_serializing_if = "Entities::is_empty")]
    pub room_outlines: Entities<RoomOutline>,
    /// Where devices and racks stand on them. Since format 14.
    #[serde(default, skip_serializing_if = "Entities::is_empty")]
    pub spots: Entities<Spot>,
    /// What somebody said of the list of what to buy. Since format 15.
    #[serde(default, skip_serializing_if = "Entities::is_empty")]
    pub purchases: Entities<Purchase>,
    #[serde(default)]
    pub interfaces: Vec<Value>,
    /// Pictures of the project's logo, and whatever else is kept here. Shared, so that
    /// steps of undo do not each hold the pictures.
    #[serde(default)]
    pub assets: Arc<Vec<Value>>,
    #[serde(default)]
    pub custom_fields: Vec<Value>,
    #[serde(flatten)]
    pub other: Other,
}
