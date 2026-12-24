//! Working out what a device is, and who makes it, from the words used for it.

use std::{collections::HashMap, sync::LazyLock};

use nexmap_model::DeviceType;

use crate::text::pattern;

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
    ("ont", DeviceType::Modem),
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
        SHORTHANDS.iter().map(|(word, kind)| ((*word).to_owned(), kind.clone())).collect();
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

/// Words that give a free-text label away, most telling first.
const LABEL_WORDS: &[(&str, DeviceType)] = &[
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

    STENCIL_MOBILE = r"smart ?phone|cell";
    STENCIL_PATCH = r"patch ?panel";
    STENCIL_FIREWALL = r"firewall|\bpix\b|\basa\b|firepower";
    STENCIL_BALANCER = r"load ?balancer|content (?:engine|switch)";
    STENCIL_CONTROLLER = r"(?:wlan|wireless(?: lan)?) controller|\bwlc\b";
    STENCIL_AP = r"access ?point|\bwap\b|wireless router";
    STENCIL_VM = r"virtual machine|\bvm\b";
    STENCIL_CONTAINER = r"container host|docker|kubernetes";
    STENCIL_UPS = r"\bups\b|uninterruptible";
    STENCIL_NAS = r"\bnas\b";
    STENCIL_STORAGE = r"storage|disk array|\bsan\b|tape (?:array|library)|\bjbod\b";
    STENCIL_SWITCH = r"switch|\bhub\b|\bbridge\b";
    STENCIL_ROUTER = r"router|gateway";
    STENCIL_SERVER = r"server|mainframe|\bhost\b";
    STENCIL_CLOUD = r"internet|\bcloud\b|\bwan\b";
    STENCIL_MODEM = r"modem|\bcsu\b";
    STENCIL_PRINTER = r"printer|plotter|copier|multi-?function|\bfax\b";
    STENCIL_CAMERA = r"camera";
    STENCIL_LAPTOP = r"laptop|notebook";
    STENCIL_PHONE = r"ip phone|telephone|\bphone\b";
    STENCIL_HANDHELD = r"tablet|\bpda\b|mobile";
    STENCIL_PC = r"\bpc\b|workstation|desktop|terminal|\buser\b|computer|\b(?:lcd|crt) monitor\b";
    STENCIL_IOT = r"\bsensor\b|\biot\b";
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
            ("Rectangle", None),
            ("Process", None),
        ] {
            assert_eq!(type_from_stencil(name), kind, "{name}");
        }
    }
}
