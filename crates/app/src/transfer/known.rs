//! The makers and models that NexMap itself offers, and others that many have. Whoever has one of them tells nobody anything
//! by its name, so they are what a safe copy keeps of the words about gear.

use std::{
    collections::HashSet,
    sync::{Arc, LazyLock},
};

use nexmap_import::MAKERS;
use nexmap_rack::models::MODELS;

use crate::editor::HARDWARE;

/// Ordinary gear that is not in the library.
#[rustfmt::skip]
const OTHERS: [(&str, &[&str]); 22] = [
    ("Cisco", &[
        "C9200-24P", "C9200-48P", "C9200L-24P-4G", "C9200L-48P-4G", "C9300-24P", "C9300-24T", "C9300-48P",
        "C9300-48T", "C9500-24Y4C", "Catalyst 9200-24P", "Catalyst 9200-48P", "Catalyst 9300-24P",
        "Catalyst 9300-48T", "Catalyst 2960-X", "Catalyst 1000-24P-4G-L", "C9120AXI", "Catalyst 9120AXI",
        "C9130AXI", "Catalyst 9130AXI", "Meraki MR46", "Meraki MX68", "Meraki MS120-24P", "IP Phone 7841",
        "IP Phone 8841", "CP-7841", "CP-8841",
    ]),
    ("Fortinet", &[
        "FortiGate 40F", "FortiGate 60E", "FortiGate 60F", "FortiGate 80F", "FortiGate 200F", "FG-40F",
        "FG-60E", "FG-60F", "FG-80F", "FG-200F", "FortiAP 231F", "FortiSwitch 124F",
    ]),
    ("Ubiquiti", &[
        "U6 Lite", "U6 Pro", "U6+", "U6 LR", "U7 Pro", "UniFi U6 Pro", "UAP-AC-Pro", "UAP-AC-Lite",
        "Dream Machine Pro", "UDM Pro", "UDM-Pro", "UDM SE", "USW-24-PoE", "USW-48-PoE", "USW-Lite-8-PoE",
        "USW-Pro-24-PoE", "G4 Bullet", "G4 Dome", "G5 Bullet", "G5 Dome",
    ]),
    ("Aruba", &["AP-505", "AP-515", "AP-535", "2930F", "6100", "6200F", "Instant On 1930"]),
    ("Juniper", &["EX2300-24P", "EX2300-48P", "EX3400-24P", "EX3400-48P", "SRX300", "SRX340"]),
    ("Palo Alto Networks", &["PA-220", "PA-410", "PA-440", "PA-820", "PA-850"]),
    ("Sophos", &["XGS 107", "XGS 116", "XGS 126", "XGS 136"]),
    ("HP", &[
        "LaserJet Pro M404dn", "LaserJet Pro M404n", "LaserJet Pro MFP M428fdw", "LaserJet Pro MFP M428fdn",
        "LaserJet Enterprise M507dn", "Color LaserJet Pro M454dw", "Color LaserJet Pro MFP M479fdw",
        "OfficeJet Pro 9010", "OfficeJet Pro 9020", "EliteBook 840 G7", "EliteBook 840 G8",
        "EliteBook 840 G9", "EliteBook 850 G8", "ProBook 450 G8", "ProBook 450 G9", "EliteDesk 800 G6",
        "ProDesk 400 G7", "ProDesk 600 G6",
    ]),
    ("Dell", &[
        "Latitude 5420", "Latitude 5430", "Latitude 5440", "Latitude 7420", "Latitude 7430", "OptiPlex 3080",
        "OptiPlex 5090", "OptiPlex 7090", "PowerEdge R640", "PowerEdge R740", "PowerEdge R660",
        "PowerEdge R760", "PowerEdge T340", "PowerEdge T350",
    ]),
    ("Lenovo", &[
        "ThinkPad T14", "ThinkPad T14s", "ThinkPad T15", "ThinkPad T16", "ThinkPad L14", "ThinkPad E14",
        "ThinkPad X1 Carbon", "ThinkPad X13", "ThinkCentre M70q", "ThinkCentre M75q", "ThinkCentre M90q",
        "ThinkSystem SR630",
    ]),
    ("Axis", &[
        "M1065-L", "M3045-V", "M3065-V", "M3115-LVE", "P1448-LE", "P3245-V", "P3245-LV", "P3245-LVE",
        "P3265-V", "P3265-LV", "P3265-LVE", "Q6075-E", "A1001", "A1601",
    ]),
    ("Hikvision", &["DS-2CD2143G0-I", "DS-2CD2143G2-I", "DS-2CD2043G2-I"]),
    ("Brother", &["HL-L2350DW", "HL-L5100DN", "MFC-L2710DW", "MFC-L5700DN"]),
    ("Epson", &["TM-T20III", "TM-T88V", "TM-T88VI"]),
    ("Zebra", &["ZD420", "ZD421", "ZT230", "ZT411"]),
    ("Yealink", &["SIP-T31P", "SIP-T43U", "SIP-T46S", "SIP-T46U", "SIP-T54W", "T46S", "T46U", "T54W"]),
    ("Grandstream", &["GXP2135", "GXP2170"]),
    ("Synology", &["DS220+", "DS224+", "DS418", "DS720+", "DS723+", "DS918+", "DS920+", "DS923+"]),
    ("QNAP", &["TS-253D", "TS-453D", "TS-464"]),
    ("Raspberry Pi", &["Raspberry Pi 4", "Raspberry Pi 4 Model B", "Raspberry Pi 5"]),
    ("Apple", &["iPad", "iPad Pro", "iMac", "Mac mini", "Mac Studio", "MacBook Air", "MacBook Pro"]),
    ("Microsoft", &["Surface Pro 7", "Surface Pro 8", "Surface Pro 9", "Surface Laptop 4"]),
];

static KNOWN: LazyLock<Arc<HashSet<String>>> = LazyLock::new(|| {
    let offered = HARDWARE.iter();
    let together = offered.clone().map(|h| format!("{} {}", h.vendor, h.model));
    let others = OTHERS.iter().flat_map(|(maker, models)| models.iter().map(move |m| format!("{maker} {m}")));
    let plain = OTHERS.iter().flat_map(|(maker, models)| models.iter().chain([maker]).copied());
    let names = offered
        .flat_map(|h| [h.vendor, h.model])
        .chain(MAKERS)
        .chain(MODELS.iter().map(|m| m.name))
        .chain(plain);
    Arc::new(names.map(str::to_owned).chain(together).chain(others).map(|name| name.to_lowercase()).collect())
});

/// Their names in small letters.
pub fn makers_and_models() -> Arc<HashSet<String>> {
    KNOWN.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_gear_is_known_with_its_maker_and_without() {
        let known = makers_and_models();
        for name in
            ["FortiGate 60F", "Cisco C9300-24P", "ThinkPad T14", "HP", "hp LaserJet Pro M404dn", "Axis"]
        {
            assert!(known.contains(&name.to_lowercase()), "{name}");
        }
        assert!(!known.contains("ds920+ (anna)"));
    }
}
