//! What a device is, from the words that people use for it. Imports and rules share
//! them, so that a word means the same in both.

use std::{collections::HashMap, sync::LazyLock};

use nexmap_model::{DeviceType, Look};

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
    ("ap", DeviceType::AccessPoint),
    ("wap", DeviceType::AccessPoint),
    ("wirelessaccesspoint", DeviceType::AccessPoint),
    ("srv", DeviceType::Server),
    ("san", DeviceType::Storage),
    ("pc", DeviceType::EndUser),
    ("computer", DeviceType::EndUser),
    ("desktopcomputer", DeviceType::EndUser),
    ("desktoppc", DeviceType::EndUser),
    ("workstation", DeviceType::EndUser),
    ("notebook", DeviceType::Laptop),
    ("phone", DeviceType::IpPhone),
    ("telephone", DeviceType::IpPhone),
    ("deskphone", DeviceType::IpPhone),
    ("voip", DeviceType::IpPhone),
    ("smartphone", DeviceType::Mobile),
    ("mobilephone", DeviceType::Mobile),
    ("cellphone", DeviceType::Mobile),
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
pub fn named_type(text: &str) -> Option<DeviceType> {
    TYPES.get(&type_key(text)).cloned()
}

/// Every word that names a type, without case or punctuation.
pub fn words() -> impl Iterator<Item = String> {
    TYPES.keys().cloned()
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
        // These have names of their own.
        for look in kind.loose_looks().filter(|l| l.is_no_ups()) {
            for word in look.also.split(' ').chain([look.label]) {
                looks.insert(type_key(word), (kind.clone(), look));
            }
        }
    }
    looks
});

/// The type a cell names, and the look when it names that too: `Dome camera`. A tablet is of the
/// type of the smartphones, and only its look says which of them it is.
pub fn named_look(text: &str) -> Option<(DeviceType, Option<&'static Look>)> {
    let both = || LOOKS.get(&type_key(text)).map(|(kind, look)| (kind.clone(), Some(*look)));
    let own = |kind: &DeviceType| (type_key(text) == "tablet").then(|| kind.look_named("tablet")).flatten();
    named_type(text).map(|kind| (kind.clone(), own(&kind))).or_else(both)
}

/// The word itself or its singular, whichever names a type: `Access points` is `Access point`.
pub fn singular(text: &str) -> Option<String> {
    let text = text.trim();
    let without = |ending: &str, instead: &str| {
        let at = text.len().checked_sub(ending.len())?;
        text.get(at..)?.eq_ignore_ascii_case(ending).then(|| format!("{}{instead}", &text[..at]))
    };
    [Some(text.to_owned()), without("s", ""), without("es", ""), without("ies", "y")]
        .into_iter()
        .flatten()
        .find(|word| named_look(word).is_some())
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
    fn a_power_strip_is_read_as_one() {
        let named = |text: &str| named_look(text).map(|(kind, look)| (kind, look.map(|l| l.key)));
        for (text, look) in [("Power strip", "strip"), ("PDU", "strip"), ("transfer switch", "transfer")] {
            assert_eq!(named(text), Some((DeviceType::Ups, Some(look))), "{text}");
        }
        assert_eq!(named("UPS"), Some((DeviceType::Ups, None)));
    }

    #[test]
    fn a_type_and_its_look_are_read_from_one_cell() {
        let named = |text: &str| named_look(text).map(|(kind, look)| (kind, look.map(|l| l.key)));
        assert_eq!(named("Dome camera"), Some((DeviceType::Camera, Some("dome"))));
        assert_eq!(named("48-port switch"), Some((DeviceType::Switch, Some("rack-48"))));
        assert_eq!(named("server, blade chassis"), Some((DeviceType::Server, Some("blade"))));
        assert_eq!(named("camera"), Some((DeviceType::Camera, None)));
        assert_eq!(named("Tablet"), Some((DeviceType::Mobile, Some("tablet"))));
        assert_eq!(named("smartphone"), Some((DeviceType::Mobile, None)));
        assert_eq!(named("dome toaster"), None);
    }

    #[test]
    fn a_plural_is_known_by_its_singular() {
        for (text, one) in [
            ("Access points", "Access point"),
            ("switches", "switch"),
            ("PCs", "PC"),
            ("proxies", "proxy"),
            ("Set-top boxes", "Set-top box"),
            ("dome cameras", "dome camera"),
            ("DNS", "DNS"),
        ] {
            assert_eq!(singular(text).as_deref(), Some(one));
        }
        assert_eq!(singular("guests"), None);
        assert_eq!(singular("s"), None);
    }
}
