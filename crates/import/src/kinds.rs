//! Working out what a device is, and who makes it, from the words used for it.

use std::{collections::HashMap, sync::LazyLock};

use nexmap_model::{Device, DeviceType, Look};

use crate::text::pattern;

/// What the app shows for a type where that is not the type's label. A test in the app
/// fails when one is missing.
const SHOWN: &[(&str, DeviceType)] = &[
    ("desktop", DeviceType::EndUser),
    ("internetprovider", DeviceType::Isp),
    ("virtualmachine", DeviceType::Vm),
    ("iotdevice", DeviceType::Iot),
    ("device", DeviceType::Generic),
    ("manageddatabase", DeviceType::ManagedDb),
    ("opticalmultiplexer", DeviceType::OpticalMux),
    ("intrusiondetection", DeviceType::IntrusionDetection),
    ("networkaccesscontrol", DeviceType::AccessControl),
    ("webappfirewall", DeviceType::WebFirewall),
    ("pointofsale", DeviceType::PointOfSale),
    ("homeappliance", DeviceType::Appliance),
    ("serverlessfunction", DeviceType::Serverless),
    ("identityprovider", DeviceType::Identity),
];

/// Shorthands and vendor-neutral synonyms. Every type's own id and label are
/// understood without being listed here.
const SHORTHANDS: &[(&str, DeviceType)] = &[
    ("rtr", DeviceType::Router),
    ("sw", DeviceType::Switch),
    ("l2switch", DeviceType::Switch),
    ("l3switch", DeviceType::Switch),
    ("fw", DeviceType::Firewall),
    ("wap", DeviceType::AccessPoint),
    ("srv", DeviceType::Server),
    ("san", DeviceType::Storage),
    ("workstation", DeviceType::EndUser),
    ("notebook", DeviceType::Laptop),
    ("phone", DeviceType::IpPhone),
    ("voip", DeviceType::IpPhone),
    ("smartphone", DeviceType::Mobile),
    ("tablet", DeviceType::Mobile),
    ("onu", DeviceType::Ont),
    ("vsat", DeviceType::SatelliteTerminal),
    ("ntp", DeviceType::TimeServer),
    ("pbx", DeviceType::PhoneSystem),
    ("dwdm", DeviceType::OpticalMux),
    ("cwdm", DeviceType::OpticalMux),
    ("sdwan", DeviceType::SdwanEdge),
    ("ips", DeviceType::IntrusionDetection),
    ("till", DeviceType::PointOfSale),
    ("television", DeviceType::Tv),
    ("nvr", DeviceType::VideoRecorder),
    ("dvr", DeviceType::VideoRecorder),
    ("robot", DeviceType::Machine),
    ("email", DeviceType::MailServer),
    ("mail", DeviceType::MailServer),
    ("website", DeviceType::WebApp),
    ("internet", DeviceType::Isp),
    ("vnet", DeviceType::Vpc),
    ("igw", DeviceType::InternetGateway),
    ("nat", DeviceType::NatGateway),
    ("vpn", DeviceType::VpnGateway),
    ("bucket", DeviceType::ObjectStorage),
];

/// Every spelling of a type, without case or punctuation.
static TYPES: LazyLock<HashMap<String, DeviceType>> = LazyLock::new(|| {
    let mut types: HashMap<_, _> =
        SHORTHANDS.iter().chain(SHOWN).map(|(word, kind)| ((*word).to_owned(), kind.clone())).collect();
    // Last, so that a shorthand can never hide a real name. Built from the model's
    // own list, so a type added there reads back from its exported label.
    for kind in DeviceType::ALL {
        types.insert(type_key(kind.as_str()), kind.clone());
        types.insert(type_key(kind.label()), kind.clone());
    }
    types
});

fn type_key(text: &str) -> String {
    text.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

/// The type a cell such as `Access Point`, `fw` or `patch-panel` names.
pub(crate) fn named_type(text: &str) -> Option<DeviceType> {
    TYPES.get(&type_key(text)).cloned()
}

/// Every look with its type, such as `dome camera`, both ways round.
static LOOKS: LazyLock<HashMap<String, (DeviceType, &'static Look)>> = LazyLock::new(|| {
    let mut looks = HashMap::new();
    for kind in DeviceType::ALL {
        for look in kind.looks() {
            for word in [look.key, look.label] {
                let shown = SHOWN.iter().filter(|(_, shown)| shown == kind).map(|(name, _)| *name);
                for whole in [kind.as_str(), kind.label()].into_iter().chain(shown) {
                    looks.entry(type_key(&format!("{word}{whole}"))).or_insert((kind.clone(), look));
                    looks.entry(type_key(&format!("{whole}{word}"))).or_insert((kind.clone(), look));
                }
            }
        }
    }
    looks
});

/// The type a cell names, and the look when it names that too: `Dome camera`.
pub(crate) fn named_look(text: &str) -> Option<(DeviceType, Option<&'static Look>)> {
    let both = || LOOKS.get(&type_key(text)).map(|(kind, look)| (kind.clone(), Some(*look)));
    named_type(text).map(|kind| (kind, None)).or_else(both)
}

/// Gives a device that has no look yet the one its words point to, if any do.
pub(crate) fn fit_look(device: &mut Device, more: &str) {
    if device.look.is_some() || device.device_type.looks().is_empty() {
        return;
    }
    let texts = [Some(device.name.as_str()), device.model.as_deref(), device.role.as_deref(), Some(more)];
    let text = texts.into_iter().flatten().collect::<Vec<_>>().join(" ").to_lowercase();
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let says = |phrase: &str| {
        let phrase: Vec<String> =
            phrase.to_lowercase().split(|c: char| !c.is_alphanumeric()).map(str::to_owned).collect();
        words.windows(phrase.len()).any(|w| w == phrase)
    };
    // Words that say as much about a place or a team as about a form.
    const VAGUE: [&str; 14] = [
        "desktop", "single", "group", "rack", "wall", "tower", "table", "box", "flat", "door", "network",
        "office", "tool", "names",
    ];
    let look = device.device_type.looks().iter().find(|look| {
        (!VAGUE.contains(&look.key) && says(look.key)) || (look.label.contains(' ') && says(look.label))
    });
    let counted = || {
        let model = device.model.as_deref()?.to_lowercase();
        let count = PORT_COUNT.captures(&model)?.get(1)?.as_str();
        (device.device_type == DeviceType::Switch).then_some(if count == "48" {
            "rack-48"
        } else {
            "rack-24"
        })
    };
    if let Some(key) = look.map(|look| look.key).or_else(counted) {
        device.set_look(key);
    }
}

/// Words that give a free-text label away, most telling first.
const LABEL_WORDS: &[(&str, DeviceType)] = &[
    ("web application firewall", DeviceType::WebFirewall),
    ("web app firewall", DeviceType::WebFirewall),
    ("cellular router", DeviceType::CellularRouter),
    ("sd-wan", DeviceType::SdwanEdge),
    ("kvm switch", DeviceType::KvmSwitch),
    ("mail server", DeviceType::MailServer),
    ("time server", DeviceType::TimeServer),
    ("proxy server", DeviceType::Proxy),
    ("dns server", DeviceType::Dns),
    ("monitoring", DeviceType::Monitoring),
    ("video recorder", DeviceType::VideoRecorder),
    ("media converter", DeviceType::MediaConverter),
    ("microwave link", DeviceType::MicrowaveLink),
    ("satellite", DeviceType::SatelliteTerminal),
    ("base station", DeviceType::BaseStation),
    ("dslam", DeviceType::Dslam),
    ("door controller", DeviceType::DoorController),
    ("card reader", DeviceType::DoorController),
    ("iot gateway", DeviceType::IotGateway),
    ("point of sale", DeviceType::PointOfSale),
    ("digital sign", DeviceType::DigitalSign),
    ("projector", DeviceType::Projector),
    ("smart speaker", DeviceType::SmartSpeaker),
    ("thermostat", DeviceType::Thermostat),
    ("doorbell", DeviceType::Doorbell),
    ("intercom", DeviceType::Intercom),
    ("game console", DeviceType::GameConsole),
    ("message broker", DeviceType::MessageBroker),
    ("ev charger", DeviceType::EvCharger),
    ("firewall", DeviceType::Firewall),
    ("router", DeviceType::Router),
    ("switch", DeviceType::Switch),
    ("access point", DeviceType::AccessPoint),
    ("access-point", DeviceType::AccessPoint),
    ("wireless", DeviceType::AccessPoint),
    ("load bal", DeviceType::LoadBalancer),
    ("server", DeviceType::Server),
    ("storage", DeviceType::Storage),
    ("cloud", DeviceType::Cloud),
    ("printer", DeviceType::Printer),
    ("camera", DeviceType::Camera),
    ("laptop", DeviceType::Laptop),
    ("workstation", DeviceType::EndUser),
    ("sensor", DeviceType::Sensor),
    ("pc", DeviceType::EndUser),
];

/// The type a label such as `Core Router` suggests.
pub(crate) fn type_from_label(label: &str) -> DeviceType {
    named_type(label).unwrap_or_else(|| {
        let label = label.to_lowercase();
        LABEL_WORDS
            .iter()
            .find(|(word, _)| label.contains(word))
            .map_or(DeviceType::Generic, |(_, kind)| kind.clone())
    })
}

/// What a neighbour says it can do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Capabilities {
    pub router: bool,
    pub switch: bool,
    pub phone: bool,
    pub access_point: bool,
    pub host: bool,
}

impl Capabilities {
    pub fn merge(&mut self, other: Self) {
        self.router |= other.router;
        self.switch |= other.switch;
        self.phone |= other.phone;
        self.access_point |= other.access_point;
        self.host |= other.host;
    }
}

pattern! {
    FIREWALL = r"firewall|\basa\d|firepower|fortigate|pan-os|palo alto|sophos|checkpoint";
    CONTROLLER = r"^air-ct|\bwlc\b|^c9800";
    ACCESS_POINT = r"^air-(?:cap|lap|ap|sap)|aironet|^c91[0-9]{2}ax|\bunifi ap|\buap\b";
    PHONE = r"ip phone|^cp-[0-9]{4}";
    ROUTING_SWITCH = r"router|\basr|\bisr|\bcsr|vyos|routeros|\bmx[0-9]";
    SERVER = r"server|linux|vmware|\besx|ubuntu|debian|centos|proxmox|docker";
    SWITCH = r"catalyst|nexus|^ws-c|^c9[0-9]{3}|^n[3579]k-|\bex[0-9]{4}|qfx|procurve|edgeswitch";
    ROUTER = r"router|\bisr|\basr|\bcsr|routeros|vyos|\bmx[0-9]|edgerouter";

    PHONE_NAME = r"^sep[0-9a-f]{12}$";
    CONTROLLER_NAME = r"(?:^|[-_.])(?:wlc|wism)[0-9]*(?:$|[-_.])";
    FIREWALL_NAME = r"(?:^|[-_.])(?:fw|firewall|asa|ftd|pa)[0-9]*(?:$|[-_.])";
    ACCESS_POINT_NAME = r"(?:^|[-_.])(?:ap|wap)[0-9]*(?:$|[-_.])";
    ROUTER_NAME = r"(?:^|[-_.])(?:rtr|router|rt|gw|edge-?rt)[0-9]*(?:$|[-_.])";
    SWITCH_NAME = r"(?:^|[-_.])(?:sw|switch|dsw|asw|csw|tor)[0-9]*(?:$|[-_.])";
    SERVER_NAME = r"(?:^|[-_.])(?:srv|server|esx|vm)[0-9]*(?:$|[-_.])";
    PRINTER_NAME = r"(?:^|[-_.])(?:pr|printer)[0-9]*(?:$|[-_.])";
    CAMERA_NAME = r"(?:^|[-_.])(?:cam|camera|cctv)[0-9]*(?:$|[-_.])";
    RECORDER_NAME = r"(?:^|[-_.])(?:nvr|dvr)[0-9]*(?:$|[-_.])";
    PLC_NAME = r"(?:^|[-_.])plc[0-9]*(?:$|[-_.])";
    TILL_NAME = r"(?:^|[-_.])(?:pos|till)[0-9]*(?:$|[-_.])";
    DNS_NAME = r"(?:^|[-_.])dns[0-9]*(?:$|[-_.])";
    TIME_NAME = r"(?:^|[-_.])ntp[0-9]*(?:$|[-_.])";
    PROXY_NAME = r"(?:^|[-_.])proxy[0-9]*(?:$|[-_.])";
    // A model that says how many ports it has, such as C9300-48P.
    PORT_COUNT = r"[a-z0-9]-?(24|48)[a-z]{0,3}\b";

    CISCO = r"\bcisco\b|catalyst|nexus|^ws-c|^c9[0-9]{3}|^n[3579]k-|^air-|^isr|^asr|^cisco";
    ARISTA = r"arista|^dcs-|^ceos";
    JUNIPER = r"juniper|junos|\b(?:ex|qfx|mx|srx|ptx)[0-9]{3,4}";
    ARUBA = r"aruba|procurve|hewlett packard enterprise|\bhpe\b";
    MIKROTIK = r"mikrotik|routeros";
    UBIQUITI = r"ubiquiti|unifi|edgeswitch|edgerouter|\buap\b";
    FORTINET = r"fortinet|fortigate|fortiswitch";
    PALO_ALTO = r"palo alto|pan-os";
    HUAWEI = r"huawei|\bvrp\b";
    DELL = r"dell|force10|powerconnect";
    EXTREME = r"extreme|exos";
    NETGEAR = r"netgear";
    TP_LINK = r"tp-link|tplink";

    STENCIL_SATELLITE = r"satellite|\bvsat\b";
    STENCIL_MICROWAVE = r"microwave|radio link|wireless bridge";
    STENCIL_STATION = r"base station|cell(?:ular)? tower|\b[eg]nodeb\b";
    STENCIL_CELLULAR = r"(?:cellular|\b4g|\b5g|\blte) (?:router|gateway)";
    STENCIL_SDWAN = r"sd-?wan";
    STENCIL_DSLAM = r"\bdslam\b";
    STENCIL_OLT = r"\bolt\b";
    STENCIL_ONT = r"\bon[tu]\b";
    STENCIL_OPTICAL = r"\b[cd]?wdm\b|\broadm\b|optical (?:multiplexer|transport)";
    STENCIL_CONVERTER = r"media ?converter";
    STENCIL_POE = r"poe injector|midspan";
    STENCIL_TAP = r"network tap|packet broker";
    STENCIL_KVM = r"\bkvm\b";
    STENCIL_TIME = r"time server|\bntp\b";
    STENCIL_PBX = r"\bpbx\b|call manager|phone system|voice gateway";
    STENCIL_WAF = r"\bwaf\b|web app(?:lication)? firewall";
    STENCIL_IDS = r"\bid[ps]s?\b|intrusion";
    STENCIL_NAC = r"\bnac\b|network access control";
    STENCIL_PROXY = r"\bproxy\b";
    STENCIL_RECORDER = r"\b[nd]vr\b|video recorder";
    STENCIL_TILL = r"point of sale|\bpos\b|cash register|\btill\b";
    STENCIL_SIGN = r"digital sign";
    STENCIL_SET_TOP = r"set-?top";
    STENCIL_TV = r"television|\btv\b";
    STENCIL_PROJECTOR = r"projector";
    STENCIL_CONFERENCE = r"conferenc|telepresence|meeting room system";
    STENCIL_ASSISTANT = r"smart speaker|voice assistant";
    STENCIL_SPEAKER = r"\b(?:loud ?)?speakers?\b";
    STENCIL_PLAYER = r"media (?:player|device)";
    STENCIL_PLC = r"\bplc\b|\brtu\b|programmable logic";
    STENCIL_MACHINE = r"\brobot\b|\bcnc\b";
    STENCIL_IOT_GATEWAY = r"iot gateway|lorawan";
    STENCIL_METER = r"(?:energy|power|smart) meter";
    STENCIL_CHARGER = r"ev charger|charging station";
    STENCIL_INTERCOM = r"intercom|door ?phone";
    STENCIL_DOOR = r"door controller|card reader|badge reader|smart lock";
    STENCIL_THERMOSTAT = r"thermostat";
    STENCIL_DOORBELL = r"doorbell";
    STENCIL_LIGHT = r"smart light|light ?bulb|luminaire";
    STENCIL_GAMES = r"game console";
    STENCIL_WEARABLE = r"smart ?watch|wearable";
    STENCIL_APPLIANCE = r"home appliance|washing machine|refrigerator";
    STENCIL_MAIL = r"\be?-?mail server|mail(?:box)? server";
    STENCIL_CDN = r"\bcdn\b|content delivery";
    STENCIL_DNS = r"\bdns\b";
    STENCIL_BROKER = r"message broker|event bus";
    STENCIL_QUEUE = r"message queue";
    STENCIL_CACHE = r"\bcache\b";
    STENCIL_IDENTITY = r"active directory|\bldap\b|identity provider";
    STENCIL_SECRETS = r"key vault|secret(?:s)? (?:store|manager)";
    STENCIL_MONITORING = r"monitoring";
    STENCIL_API = r"api gateway";
    STENCIL_SERVERLESS = r"serverless|cloud function";
    STENCIL_WEB = r"web ?site|web app";
    STENCIL_SENSOR = r"\bsensor\b|smoke detector";
    STENCIL_MOBILE = r"smart ?phone|cell";
    STENCIL_PATCH = r"patch ?panel";
    STENCIL_FIREWALL = r"firewall|\bpix\b|\basa\b|firepower";
    STENCIL_BALANCER = r"load ?balancer|content (?:engine|switch)";
    STENCIL_CONTROLLER = r"(?:wlan|wireless(?: lan)?) controller|\bwlc\b";
    STENCIL_AP = r"access ?point|\bwap\b|wireless router";
    STENCIL_VM = r"virtual machine|\bvm\b";
    STENCIL_CONTAINER = r"container host|docker|kubernetes";
    STENCIL_UPS = r"\bups\b|uninterruptible|power-device";
    STENCIL_NAS = r"\bnas\b";
    STENCIL_STORAGE = r"storage|disk array|\bsan\b|tape (?:array|library)|\bjbod\b";
    STENCIL_SWITCH = r"switch|\bhub\b|\bbridge\b";
    STENCIL_ROUTER = r"router|gateway";
    STENCIL_SERVER = r"server|mainframe|\bhost\b";
    STENCIL_CLOUD = r"internet|\bcloud\b|\bwan\b";
    STENCIL_MODEM = r"modem|\bcsu\b";
    STENCIL_PRINTER = r"printer|plotter|copier|multi-?function|\bfax\b";
    STENCIL_CAMERA = r"camera|webcam|\bcctv\b";
    STENCIL_LAPTOP = r"laptop|notebook";
    STENCIL_PHONE = r"ip phone|telephone|\bphone\b";
    STENCIL_HANDHELD = r"tablet|\bpda\b|mobile";
    STENCIL_PC = r"\bpc\b|workstation|desktop|terminal|\buser\b|computer|\b(?:lcd|crt) monitor\b";
    STENCIL_IOT = r"\biot\b";
    STENCIL_RACK = r"\brack\b|\bcabinet\b";
}

/// The maker a model or software description names.
pub(crate) fn vendor(text: &str) -> Option<&'static str> {
    let text = text.to_lowercase();
    let makers = [
        (&CISCO, "Cisco"),
        (&ARISTA, "Arista"),
        (&JUNIPER, "Juniper"),
        (&ARUBA, "Aruba"),
        (&MIKROTIK, "MikroTik"),
        (&UBIQUITI, "Ubiquiti"),
        (&FORTINET, "Fortinet"),
        (&PALO_ALTO, "Palo Alto Networks"),
        (&HUAWEI, "Huawei"),
        (&DELL, "Dell"),
        (&EXTREME, "Extreme Networks"),
        (&NETGEAR, "Netgear"),
        (&TP_LINK, "TP-Link"),
    ];
    makers.iter().find(|(words, _)| words.is_match(&text)).map(|(_, maker)| *maker)
}

/// The type a host name such as `core-sw1` or `fw-01` suggests.
fn type_from_name(name: &str) -> DeviceType {
    let name = name.to_lowercase();
    let hints = [
        (&PHONE_NAME, DeviceType::IpPhone),
        (&CONTROLLER_NAME, DeviceType::WirelessController),
        (&FIREWALL_NAME, DeviceType::Firewall),
        (&ACCESS_POINT_NAME, DeviceType::AccessPoint),
        (&ROUTER_NAME, DeviceType::Router),
        (&SWITCH_NAME, DeviceType::Switch),
        (&SERVER_NAME, DeviceType::Server),
        (&PRINTER_NAME, DeviceType::Printer),
        (&CAMERA_NAME, DeviceType::Camera),
        (&RECORDER_NAME, DeviceType::VideoRecorder),
        (&PLC_NAME, DeviceType::Plc),
        (&TILL_NAME, DeviceType::PointOfSale),
        (&DNS_NAME, DeviceType::Dns),
        (&TIME_NAME, DeviceType::TimeServer),
        (&PROXY_NAME, DeviceType::Proxy),
    ];
    hints.into_iter().find(|(hint, _)| hint.is_match(&name)).map_or(DeviceType::Generic, |(_, kind)| kind)
}

/// Weighs everything known about a device, strongest evidence first.
pub(crate) fn decide_type(name: &str, model: &str, about: &str, can: Capabilities) -> DeviceType {
    // Patterns for bare model numbers must not trip over a leading "cisco ".
    let model = model.to_lowercase();
    let model = model.strip_prefix("cisco ").unwrap_or(&model).trim_start();
    let text = format!("{model} {}", about.to_lowercase());

    if FIREWALL.is_match(&text) {
        return DeviceType::Firewall;
    }
    if CONTROLLER.is_match(&text) {
        return DeviceType::WirelessController;
    }
    if can.access_point || ACCESS_POINT.is_match(&text) {
        return DeviceType::AccessPoint;
    }
    if can.phone || PHONE.is_match(&text) {
        return DeviceType::IpPhone;
    }
    match (can.router, can.switch) {
        // A layer 3 switch claims both, and so does a router with a switch module.
        (true, true) if ROUTING_SWITCH.is_match(&text) => return DeviceType::Router,
        (_, true) => return DeviceType::Switch,
        (true, false) => return DeviceType::Router,
        (false, false) => {}
    }
    if can.host {
        return if SERVER.is_match(&text) { DeviceType::Server } else { DeviceType::EndUser };
    }
    if SWITCH.is_match(&text) {
        return DeviceType::Switch;
    }
    if ROUTER.is_match(&text) {
        return DeviceType::Router;
    }
    type_from_name(name)
}

/// The best guess from a name and model alone.
pub(crate) fn guess_type(name: &str, model: &str) -> DeviceType {
    decide_type(name, model, "", Capabilities::default())
}

/// The type of a drawing stencil, from the names used in network, Cisco and
/// rack stencil sets.
pub(crate) fn type_from_stencil(name: &str) -> Option<DeviceType> {
    let lower = name.to_lowercase();
    let stencils = [
        (&STENCIL_SATELLITE, DeviceType::SatelliteTerminal),
        (&STENCIL_MICROWAVE, DeviceType::MicrowaveLink),
        (&STENCIL_STATION, DeviceType::BaseStation),
        (&STENCIL_CELLULAR, DeviceType::CellularRouter),
        (&STENCIL_SDWAN, DeviceType::SdwanEdge),
        (&STENCIL_DSLAM, DeviceType::Dslam),
        (&STENCIL_OLT, DeviceType::Olt),
        (&STENCIL_ONT, DeviceType::Ont),
        (&STENCIL_OPTICAL, DeviceType::OpticalMux),
        (&STENCIL_CONVERTER, DeviceType::MediaConverter),
        (&STENCIL_POE, DeviceType::PoeInjector),
        (&STENCIL_TAP, DeviceType::NetworkTap),
        (&STENCIL_KVM, DeviceType::KvmSwitch),
        (&STENCIL_TIME, DeviceType::TimeServer),
        (&STENCIL_PBX, DeviceType::PhoneSystem),
        (&STENCIL_WAF, DeviceType::WebFirewall),
        (&STENCIL_IDS, DeviceType::IntrusionDetection),
        (&STENCIL_NAC, DeviceType::AccessControl),
        (&STENCIL_PROXY, DeviceType::Proxy),
        (&STENCIL_RECORDER, DeviceType::VideoRecorder),
        (&STENCIL_TILL, DeviceType::PointOfSale),
        (&STENCIL_SIGN, DeviceType::DigitalSign),
        (&STENCIL_SET_TOP, DeviceType::SetTopBox),
        (&STENCIL_TV, DeviceType::Tv),
        (&STENCIL_PROJECTOR, DeviceType::Projector),
        (&STENCIL_CONFERENCE, DeviceType::ConferenceUnit),
        (&STENCIL_ASSISTANT, DeviceType::SmartSpeaker),
        (&STENCIL_SPEAKER, DeviceType::Speaker),
        (&STENCIL_PLAYER, DeviceType::MediaPlayer),
        (&STENCIL_PLC, DeviceType::Plc),
        (&STENCIL_MACHINE, DeviceType::Machine),
        (&STENCIL_IOT_GATEWAY, DeviceType::IotGateway),
        (&STENCIL_METER, DeviceType::Meter),
        (&STENCIL_CHARGER, DeviceType::EvCharger),
        (&STENCIL_INTERCOM, DeviceType::Intercom),
        (&STENCIL_DOOR, DeviceType::DoorController),
        (&STENCIL_THERMOSTAT, DeviceType::Thermostat),
        (&STENCIL_DOORBELL, DeviceType::Doorbell),
        (&STENCIL_LIGHT, DeviceType::Light),
        (&STENCIL_GAMES, DeviceType::GameConsole),
        (&STENCIL_WEARABLE, DeviceType::Wearable),
        (&STENCIL_APPLIANCE, DeviceType::Appliance),
        (&STENCIL_MAIL, DeviceType::MailServer),
        (&STENCIL_CDN, DeviceType::Cdn),
        (&STENCIL_DNS, DeviceType::Dns),
        (&STENCIL_BROKER, DeviceType::MessageBroker),
        (&STENCIL_QUEUE, DeviceType::Queue),
        (&STENCIL_CACHE, DeviceType::Cache),
        (&STENCIL_IDENTITY, DeviceType::Identity),
        (&STENCIL_SECRETS, DeviceType::SecretStore),
        (&STENCIL_MONITORING, DeviceType::Monitoring),
        (&STENCIL_API, DeviceType::ApiGateway),
        (&STENCIL_SERVERLESS, DeviceType::Serverless),
        (&STENCIL_WEB, DeviceType::WebApp),
        (&STENCIL_SENSOR, DeviceType::Sensor),
        (&STENCIL_MOBILE, DeviceType::Mobile),
        (&STENCIL_PATCH, DeviceType::PatchPanel),
        (&STENCIL_FIREWALL, DeviceType::Firewall),
        (&STENCIL_BALANCER, DeviceType::LoadBalancer),
        (&STENCIL_CONTROLLER, DeviceType::WirelessController),
        (&STENCIL_AP, DeviceType::AccessPoint),
        (&STENCIL_VM, DeviceType::Vm),
        (&STENCIL_CONTAINER, DeviceType::Container),
        (&STENCIL_UPS, DeviceType::Ups),
        (&STENCIL_NAS, DeviceType::Nas),
        (&STENCIL_STORAGE, DeviceType::Storage),
        (&STENCIL_SWITCH, DeviceType::Switch),
        (&STENCIL_ROUTER, DeviceType::Router),
        (&STENCIL_SERVER, DeviceType::Server),
        (&STENCIL_CLOUD, DeviceType::Cloud),
        (&STENCIL_MODEM, DeviceType::Modem),
        (&STENCIL_PRINTER, DeviceType::Printer),
        (&STENCIL_CAMERA, DeviceType::Camera),
        (&STENCIL_LAPTOP, DeviceType::Laptop),
        (&STENCIL_PHONE, DeviceType::IpPhone),
        (&STENCIL_HANDHELD, DeviceType::Mobile),
        (&STENCIL_PC, DeviceType::EndUser),
        (&STENCIL_IOT, DeviceType::Iot),
        (&STENCIL_RACK, DeviceType::Rack),
    ];
    stencils
        .into_iter()
        .find(|(words, _)| words.is_match(&lower))
        .map(|(_, kind)| kind)
        // Some stencils carry a product name: "Nexus 7000", "ASR 9010".
        .or_else(|| Some(guess_type("", name)).filter(|kind| *kind != DeviceType::Generic))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_type_reads_back_from_its_id_and_its_label() {
        for kind in DeviceType::ALL {
            assert_eq!(named_type(kind.as_str()).as_ref(), Some(kind));
            assert_eq!(named_type(kind.label()).as_ref(), Some(kind));
        }
    }

    #[test]
    fn shorthands_and_punctuation_are_understood() {
        for (text, kind) in [
            ("PATCH_PANEL", DeviceType::PatchPanel),
            ("vpc/vnet", DeviceType::Vpc),
            ("ip_phone", DeviceType::IpPhone),
            ("Access Point", DeviceType::AccessPoint),
            ("rtr", DeviceType::Router),
            ("wap", DeviceType::AccessPoint),
            ("internet", DeviceType::Isp),
            ("IGW", DeviceType::InternetGateway),
            ("bucket", DeviceType::ObjectStorage),
        ] {
            assert_eq!(named_type(text), Some(kind), "{text}");
        }
        assert_eq!(named_type("frobnicator"), None);
        assert_eq!(named_type(""), None);
    }

    #[test]
    fn a_type_and_its_look_are_read_from_one_cell() {
        let named = |text: &str| named_look(text).map(|(kind, look)| (kind, look.map(|l| l.key)));
        assert_eq!(named("Dome camera"), Some((DeviceType::Camera, Some("dome"))));
        assert_eq!(named("48-port switch"), Some((DeviceType::Switch, Some("rack-48"))));
        assert_eq!(named("server, blade chassis"), Some((DeviceType::Server, Some("blade"))));
        assert_eq!(named("camera"), Some((DeviceType::Camera, None)));
        assert_eq!(named("dome toaster"), None);
    }

    #[test]
    fn a_look_is_fitted_only_where_the_words_say_so() {
        let fitted = |kind: DeviceType, name: &str, model: &str, more: &str| {
            let mut device = Device::new(kind, 0., 0., "l".into());
            (device.name, device.model) = (name.into(), Some(model.into()));
            fit_look(&mut device, more);
            device.look
        };
        assert_eq!(fitted(DeviceType::Camera, "CAM-1", "", "Dome camera").as_deref(), Some("dome"));
        assert_eq!(fitted(DeviceType::Switch, "SW-1", "C9300-48P", "").as_deref(), Some("rack-48"));
        assert_eq!(fitted(DeviceType::Switch, "SW-1", "C9300-24T", ""), None, "that is the usual one");
        assert_eq!(fitted(DeviceType::Server, "blade-7", "", "").as_deref(), Some("blade"));
        assert_eq!(fitted(DeviceType::Switch, "Office desktop 48", "", ""), None);
        assert_eq!(fitted(DeviceType::Queue, "dome", "", ""), None);
    }

    #[test]
    fn stencils_from_the_usual_sets_are_recognised() {
        for (name, kind) in [
            ("Router", Some(DeviceType::Router)),
            ("Workgroup switch", Some(DeviceType::Switch)),
            ("Wireless access point", Some(DeviceType::AccessPoint)),
            ("Smart phone", Some(DeviceType::Mobile)),
            ("Telephone", Some(DeviceType::IpPhone)),
            ("ASA 5500", Some(DeviceType::Firewall)),
            ("Patch panel", Some(DeviceType::PatchPanel)),
            ("Database server", Some(DeviceType::Server)),
            ("Nexus 7000", Some(DeviceType::Switch)),
            ("Door controller", Some(DeviceType::DoorController)),
            ("Web server", Some(DeviceType::Server)),
            ("Mail server", Some(DeviceType::MailServer)),
            ("Cellular router", Some(DeviceType::CellularRouter)),
            ("Rectangle", None),
            ("Process", None),
        ] {
            assert_eq!(type_from_stencil(name), kind, "{name}");
        }
    }
}
