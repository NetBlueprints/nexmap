//! Every look a device can have, and the drawing behind each.
//!
//! A type keeps its place in the network whatever it looks like: a camera on a
//! ceiling and one on a pole are both cameras. The first look listed for a type
//! is its usual one.

mod behind;
mod compute;
mod endpoints;
mod network;
mod parts;
mod places;
mod software;
mod telecom;

use std::f32::consts::{PI, TAU};
use std::sync::LazyLock;

use crate::Device;
use crate::devices3d::*;
use crate::model::LedKind::{Activity, Link, Power};
use crate::model::{Line, Material};
use crate::path::Pt;
use crate::solid::{Axis, Block, Builder, Face, Skin, V3, arc, curve, ring, round_rect};
use Material::{Accent, Body, BodySide, BodyTop, Glass, Metal, Port, Print};
use parts::*;

pub use behind::{Seen, seen};

const BODY: Skin = Skin::Body;

type Draw = fn(&mut Builder);

/// One form a type of device comes in, such as a dome among the cameras.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Look(u16);

impl std::fmt::Debug for Look {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.device().slug(), self.slug())
    }
}

/// The usual look, so that a type can be drawn without choosing one.
impl From<Device> for Look {
    fn from(device: Device) -> Look {
        Look(FIRST[device as usize])
    }
}

impl Look {
    pub(crate) const COUNT: usize = LOOKS.len();

    /// Every look of every device, in document order.
    pub fn all() -> impl Iterator<Item = Look> {
        (0..Self::COUNT as u16).map(Look)
    }

    /// The looks of one device, the usual one first.
    pub fn of(device: Device) -> impl Iterator<Item = Look> {
        (FIRST[device as usize]..FIRST[device as usize + 1]).map(Look)
    }

    /// The look a file names. A word this version does not know is drawn as usual.
    pub fn named(device: Device, slug: Option<&str>) -> Look {
        let Some(slug) = slug else { return device.into() };
        // Files keep these two as a UPS. They are drawn as what comes closest, and not as a battery.
        let slug = match (device, slug) {
            (Device::Ups, "strip") => "block",
            (Device::Ups, "transfer") => "rack",
            _ => slug,
        };
        Self::of(device).find(|look| look.slug() == slug).unwrap_or(device.into())
    }

    pub fn device(self) -> Device {
        LOOKS[self.0 as usize].0
    }

    /// The word used in files.
    pub fn slug(self) -> &'static str {
        LOOKS[self.0 as usize].1
    }

    /// A word of its own among all looks, for the parts of a picture: `camera` for the
    /// usual one, `camera-dome` for another.
    pub fn name(self) -> &'static str {
        static NAMES: LazyLock<Vec<String>> = LazyLock::new(|| {
            let name = |look: Look| match Look::from(look.device()) == look {
                true => look.device().slug().to_owned(),
                false => format!("{}-{}", look.device().slug(), look.slug()),
            };
            Look::all().map(name).collect()
        });
        NAMES.get(self.index()).map_or("device", String::as_str)
    }

    pub(crate) fn index(self) -> usize {
        self.0 as usize
    }

    pub(crate) fn draw(self, b: &mut Builder) {
        LOOKS[self.0 as usize].2(b);
    }
}

macro_rules! looks {
    ($($device:ident { $($slug:literal = $draw:path,)* })*) => {
        static LOOKS: [(Device, &str, Draw); [$($(($slug),)*)*].len()] =
            [$($((Device::$device, $slug, $draw as Draw),)*)*];

        /// Where each device's looks begin, and one more for the end of the last.
        static FIRST: [u16; Device::ALL.len() + 1] = {
            let counts = [$([$($slug),*].len()),*];
            let order = [$(Device::$device as usize),*];
            assert!(counts.len() == Device::ALL.len(), "every device needs a look");
            let mut first = [0; Device::ALL.len() + 1];
            let mut i = 0;
            while i < counts.len() {
                assert!(order[i] == i, "looks are listed in the order of the devices");
                first[i + 1] = first[i] + counts[i] as u16;
                i += 1;
            }
            first
        };
    };
}

looks! {
    Router {
        "wifi" = router, "rack" = network::router_rack, "chassis" = network::router_chassis,
        "desktop" = network::router_desktop, "rail" = network::router_rail, "virtual" = network::router_virtual,
    }
    Switch {
        "rack-24" = switch, "desktop" = network::switch_desktop, "rack-48" = network::switch_48,
        "fibre" = network::switch_fibre, "stack" = network::switch_stack, "chassis" = network::switch_chassis,
        "rail" = network::switch_rail,
    }
    Firewall {
        "wall" = firewall, "desktop" = network::firewall_desktop, "rack" = network::firewall_rack,
        "chassis" = network::firewall_chassis, "virtual" = network::firewall_virtual,
    }
    AccessPoint {
        "ceiling" = access_point, "wall" = network::ap_wall, "outdoor" = network::ap_outdoor,
        "omni" = network::ap_omni, "sector" = network::ap_sector, "mesh" = network::ap_mesh,
    }
    WirelessController {
        "rack" = wireless_controller, "desktop" = network::wlc_desktop, "virtual" = network::wlc_virtual,
    }
    Server {
        "group" = server, "tower" = compute::server_tower, "rack-1u" = compute::server_1u,
        "rack-2u" = compute::server_2u, "gpu" = compute::server_gpu, "blade" = compute::server_blade,
        "mini" = compute::server_mini,
    }
    Storage {
        "shelf" = storage, "flash" = compute::storage_flash, "top-loading" = compute::storage_jbod,
        "tape" = compute::storage_tape, "cabinet" = compute::storage_cabinet,
    }
    LoadBalancer {
        "appliance" = load_balancer, "rack" = network::balancer_rack, "virtual" = network::balancer_virtual,
    }
    EndUser {
        "desktop" = desktop, "tower" = endpoints::pc_tower, "all-in-one" = endpoints::pc_all_in_one,
        "two-screens" = endpoints::pc_dual, "thin" = endpoints::pc_thin,
    }
    Printer {
        "desktop" = printer, "office" = endpoints::printer_office, "plotter" = endpoints::printer_plotter,
        "label" = endpoints::printer_label,
    }
    Iot {
        "board" = iot, "hub" = endpoints::iot_hub, "plug" = endpoints::iot_plug, "tag" = endpoints::iot_tag,
    }
    Isp {
        "tower" = isp, "exchange" = telecom::isp_exchange, "cabinet" = telecom::street_cabinet,
    }
    Cloud {
        "cloud" = cloud, "internet" = telecom::cloud_internet, "private" = telecom::cloud_private,
    }
    Vm { "single" = vm, "desktop" = compute::vm_desktop, "group" = compute::vm_group, }
    Container { "single" = container, "group" = compute::container_group, }
    Rack {
        "cabinet" = rack, "two-post" = compute::rack_open, "four-post" = compute::rack_frame,
        "wall" = compute::rack_wall,
    }
    PatchPanel {
        "copper-24" = patch_panel, "copper-48" = compute::patch_48, "fibre" = compute::patch_fibre,
        "angled" = compute::patch_angled, "wall-box" = compute::patch_wall_box,
        "punch-down" = compute::patch_punch_down,
    }
    Ups {
        "tower" = ups, "rack" = compute::ups_rack, "block" = compute::ups_block, "cabinet" = compute::ups_cabinet,
    }
    Camera {
        "bullet" = camera, "dome" = endpoints::camera_dome, "turret" = endpoints::camera_turret,
        "ptz" = endpoints::camera_ptz, "fisheye" = endpoints::camera_fisheye,
    }
    Laptop {
        "laptop" = laptop, "convertible" = endpoints::laptop_convertible, "rugged" = endpoints::laptop_rugged,
        "docked" = endpoints::laptop_docked,
    }
    IpPhone {
        "desk" = ip_phone, "conference" = endpoints::phone_conference, "cordless" = endpoints::phone_cordless,
        "video" = endpoints::phone_video,
    }
    Mobile { "phone" = mobile, "tablet" = endpoints::mobile_tablet, "scanner" = endpoints::mobile_scanner, }
    Modem { "upright" = modem, "flat" = endpoints::modem_flat, "stick" = endpoints::modem_stick, }
    Nas {
        "four-bay" = nas, "two-bay" = compute::nas_two_bay, "eight-bay" = compute::nas_eight_bay,
        "rack" = compute::nas_rack,
    }
    Vpc { "network" = vpc, }
    CloudSubnet { "subnet" = cloud_subnet, }
    InternetGateway { "gateway" = internet_gateway, }
    NatGateway { "gateway" = nat_gateway, }
    RouteTable { "table" = route_table, }
    SecurityGroup { "group" = security_group, }
    VpnGateway { "tunnel" = vpn_gateway, "concentrator" = network::vpn_concentrator, }
    Kubernetes { "cluster" = kubernetes, }
    ManagedDb { "single" = managed_db, "replicas" = compute::db_replicas, }
    ObjectStorage { "bucket" = object_storage, }

    SdwanEdge {
        "desktop" = network::sdwan, "rack" = network::sdwan_rack, "virtual" = network::sdwan_virtual,
    }
    CellularRouter {
        "desktop" = telecom::cellular_desktop, "rugged" = telecom::cellular_rugged,
        "outdoor" = telecom::cellular_outdoor,
    }
    MediaConverter {
        "box" = telecom::converter_box, "rail" = telecom::converter_rail, "chassis" = telecom::converter_chassis,
    }
    PoeInjector { "single" = telecom::poe_single, "rack" = telecom::poe_midspan, }
    NetworkTap { "inline" = telecom::tap_inline, "rack" = telecom::tap_broker, }
    KvmSwitch { "desktop" = telecom::kvm_switch, "drawer" = telecom::kvm_drawer, }
    TimeServer { "rack" = telecom::time_rack, "aerial" = telecom::time_aerial, }
    PhoneSystem { "rack" = telecom::pbx_rack, "wall" = telecom::pbx_wall, }
    SatelliteTerminal {
        "dish" = telecom::satellite_dish, "flat" = telecom::satellite_flat, "radome" = telecom::satellite_radome,
    }
    MicrowaveLink {
        "drum" = telecom::microwave_drum, "flat" = telecom::microwave_flat, "grid" = telecom::microwave_grid,
    }
    BaseStation {
        "mast" = telecom::station_mast, "small-cell" = telecom::station_small_cell,
        "rooftop" = telecom::station_rooftop,
    }
    Dslam { "chassis" = telecom::dslam_chassis, "cabinet" = telecom::street_cabinet, }
    Olt { "chassis" = telecom::olt_chassis, "rack" = telecom::olt_compact, }
    Ont { "wall" = telecom::ont_wall, "upright" = telecom::ont_desktop, "module" = telecom::ont_module, }
    OpticalMux { "chassis" = telecom::wdm_chassis, "passive" = telecom::wdm_passive, }

    IntrusionDetection { "appliance" = network::ids, "virtual" = network::ids_virtual, }
    AccessControl { "appliance" = network::nac, "virtual" = network::nac_virtual, }
    WebFirewall { "appliance" = network::waf, "virtual" = network::waf_virtual, }
    Proxy { "proxy" = software::proxy, }

    PointOfSale {
        "till" = places::pos_till, "tablet" = places::pos_tablet, "kiosk" = places::pos_kiosk,
        "card" = places::pos_terminal,
    }
    DigitalSign { "totem" = places::sign_totem, "wall" = places::sign_wall, "menu" = places::sign_menu, }
    Tv { "stand" = places::tv, }
    ConferenceUnit {
        "bar" = places::conference_bar, "cart" = places::conference_cart, "table" = places::conference_table,
    }
    Projector { "table" = places::projector_table, "ceiling" = places::projector_ceiling, }
    SetTopBox { "box" = places::box_top, "stick" = places::box_stick, }
    MediaPlayer { "box" = places::player_box, "rack" = places::player_rack, }
    Speaker {
        "ceiling" = places::speaker_ceiling, "horn" = places::speaker_horn, "column" = places::speaker_column,
    }
    VideoRecorder { "desktop" = places::recorder_desktop, "rack" = places::recorder_rack, }

    Plc { "modular" = places::plc_modular, "compact" = places::plc_compact, "panel" = places::plc_panel, }
    Machine {
        "robot" = places::machine_robot, "tool" = places::machine_tool, "vehicle" = places::machine_vehicle,
    }
    IotGateway {
        "desktop" = places::gateway_desktop, "rail" = places::gateway_rail, "outdoor" = places::gateway_outdoor,
    }
    Sensor {
        "climate" = places::sensor_climate, "motion" = places::sensor_motion, "contact" = places::sensor_contact,
        "probe" = places::sensor_probe, "smoke" = places::sensor_smoke,
    }
    Meter { "wall" = places::meter_wall, "rail" = places::meter_rail, }
    EvCharger { "wall" = places::charger_wall, "post" = places::charger_post, }
    DoorController {
        "panel" = places::door_panel, "reader" = places::door_reader, "keypad" = places::door_keypad,
        "lock" = places::door_lock,
    }
    Intercom { "door" = places::intercom_door, "video" = places::intercom_video, "indoor" = places::intercom_indoor, }

    SmartSpeaker {
        "round" = places::assistant_round, "tall" = places::assistant_tall, "display" = places::assistant_display,
    }
    Thermostat {
        "round" = places::thermostat_round, "square" = places::thermostat_square, "valve" = places::thermostat_valve,
    }
    Doorbell { "slim" = places::doorbell_slim, "wide" = places::doorbell_wide, }
    Light {
        "bulb" = places::light_bulb, "panel" = places::light_panel, "street" = places::light_street,
        "switch" = places::light_switch,
    }
    GameConsole {
        "upright" = places::console_upright, "flat" = places::console_flat, "handheld" = places::console_handheld,
    }
    Wearable { "watch" = endpoints::watch, "band" = endpoints::band, "headset" = endpoints::headset, }
    Appliance {
        "washer" = places::appliance_washer, "fridge" = places::appliance_fridge, "vacuum" = places::appliance_vacuum,
    }

    WebApp { "app" = software::web_app, }
    ApiGateway { "gateway" = software::api_gateway, }
    Serverless { "function" = software::serverless, }
    Queue { "queue" = software::queue, }
    MessageBroker { "broker" = software::broker, }
    Cache { "cache" = software::cache, }
    Cdn { "network" = software::cdn, }
    Dns { "names" = software::dns, }
    Identity { "badge" = software::identity, }
    SecretStore { "safe" = software::secret_store, }
    Monitoring { "dashboard" = software::monitoring, }
    MailServer { "mail" = software::mail, }
    Repository { "branches" = software::repository, }

    Generic { "box" = generic, "rack" = compute::generic_rack, "wall" = compute::generic_wall, }
}
