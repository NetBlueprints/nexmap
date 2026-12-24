//! Which devices take a configuration, and in which syntax.

use nexmap_model::{Device, DeviceType};
use nexmap_rack::gear;

use super::sanitise;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Syntax {
    CiscoIos,
    AristaEos,
    Junos,
    ArubaCx,
    RouterOs,
    Netplan,
}

impl Syntax {
    pub const ALL: [Self; 6] =
        [Self::CiscoIos, Self::AristaEos, Self::Junos, Self::ArubaCx, Self::RouterOs, Self::Netplan];

    pub fn label(self) -> &'static str {
        match self {
            Self::CiscoIos => "Cisco IOS / IOS-XE",
            Self::AristaEos => "Arista EOS",
            Self::Junos => "Juniper Junos (set)",
            Self::ArubaCx => "Aruba AOS-CX",
            Self::RouterOs => "MikroTik RouterOS",
            Self::Netplan => "Linux netplan",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::CiscoIos | Self::AristaEos | Self::ArubaCx => "cfg",
            Self::Junos => "conf",
            Self::RouterOs => "rsc",
            Self::Netplan => "yaml",
        }
    }
}

/// How sure the choice of a syntax is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fit {
    /// The vendor or the type says so.
    Match,
    /// Nothing says, and this is why it is a guess.
    Guess(String),
    /// The vendor is known and speaks none of them. The syntax is only an example.
    Unsupported(String),
}

impl Fit {
    pub(super) fn reason(&self) -> Option<&str> {
        match self {
            Self::Match => None,
            Self::Guess(why) | Self::Unsupported(why) => Some(why),
        }
    }
}

/// How a device treats its ports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Role {
    Switch,
    Router,
    Host,
}

impl Role {
    pub fn of(kind: &DeviceType) -> Self {
        match kind {
            DeviceType::Server | DeviceType::Vm => Self::Host,
            DeviceType::Switch | DeviceType::AccessPoint | DeviceType::WirelessController => Self::Switch,
            _ => Self::Router,
        }
    }
}

/// A word of `text` that starts with `prefix` and goes on with digits, and those
/// digits.
fn model_number<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    text.split(|c: char| !c.is_ascii_alphanumeric()).find_map(|word| {
        let rest = word.strip_prefix(prefix)?;
        rest.starts_with(|c: char| c.is_ascii_digit()).then_some(rest)
    })
}

fn has_word(text: &str, word: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == word)
}

/// The syntax a device most likely speaks, from its type, vendor and model.
pub fn default_syntax(device: &Device) -> (Syntax, Fit) {
    let lower = |t: &Option<String>| t.as_deref().unwrap_or_default().trim().to_lowercase();
    let (vendor, model) = (lower(&device.vendor), lower(&device.model));
    let all = format!("{vendor} {model}");
    let has = |words: &[&str]| words.iter().any(|w| all.contains(w));
    let none = |what: &str, shown: Syntax| {
        let why = format!("NexMap has no syntax for {what}. {} is only shown as an example", shown.label());
        (shown, Fit::Unsupported(why))
    };
    // A model alone is enough when it starts the way only one maker's do.
    let starts = |prefixes: &[&str]| {
        vendor.is_empty()
            && prefixes
                .iter()
                .any(|p| model.strip_prefix(p).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit())))
    };
    if Role::of(&device.device_type) == Role::Host {
        return if has(&["windows", "hyper-v", "hyperv", "esxi", "vmware", "vsphere"]) {
            none("this operating system", Syntax::Netplan)
        } else {
            (Syntax::Netplan, Fit::Match)
        };
    }
    if has(&["mikrotik", "routeros"]) || starts(&["ccr", "crs", "rb"]) {
        return (Syntax::RouterOs, Fit::Match);
    }
    if has(&["arista"]) {
        return (Syntax::AristaEos, Fit::Match);
    }
    if has(&["juniper", "junos"]) || starts(&["ex", "qfx", "mx", "srx", "acx", "ptx"]) {
        return (Syntax::Junos, Fit::Match);
    }
    let cisco_model = vendor.is_empty()
        && (["cisco", "catalyst", "nexus"].iter().any(|w| model.contains(w))
            || ["isr", "asr", "c9"].iter().any(|p| model.starts_with(p)));
    if vendor.contains("cisco") || cisco_model {
        let number = |prefix| model_number(&all, prefix).is_some();
        let nexus = has(&["nexus", "nx-os", "nxos"])
            || model_number(&all, "n").is_some_and(|n| n.starts_with('9') || n[1..].starts_with('k'));
        let what = if nexus {
            "Cisco NX-OS"
        } else if has(&["ios-xr", "iosxr", "asr 9", "asr-9", "asr9"])
            || all.split(' ').any(|w| w.starts_with("ncs"))
        {
            "Cisco IOS-XR"
        } else if has(&["meraki"]) || number("ms") || number("mx") || number("mr") {
            "Cisco Meraki"
        } else if has(&["firepower"])
            || has_word(&all, "asa")
            || has_word(&all, "ftd")
            || number("asa")
            || number("fpr")
            || device.device_type == DeviceType::Firewall
        {
            "Cisco firewalls"
        } else if number("sg") || number("cbs") {
            "Cisco Small Business switches"
        } else {
            return (Syntax::CiscoIos, Fit::Match);
        };
        return none(what, Syntax::CiscoIos);
    }
    if vendor.contains("aruba")
        || has_word(&vendor, "hp")
        || has_word(&vendor, "hpe")
        || vendor.contains("hewlett")
    {
        let series = |n: &str| {
            let digits: String = n.chars().take_while(char::is_ascii_digit).collect();
            matches!(digits.as_str(), "4100" | "9300" | "10000")
                || digits.len() == 4
                    && (digits.starts_with("60")
                        || ["61", "62", "63", "64", "83", "84"].iter().any(|p| digits.starts_with(p)))
        };
        let words = |t: &str| t.split(|c: char| !c.is_ascii_alphanumeric()).any(series);
        return if has_word(&model, "cx") || words(&model) {
            (Syntax::ArubaCx, Fit::Match)
        } else if device.device_type == DeviceType::Switch && model.is_empty() {
            (Syntax::ArubaCx, Fit::Guess("no model is set, so AOS-CX is a guess".into()))
        } else {
            let own = [&device.vendor, &device.model].map(|t| t.as_deref().unwrap_or_default()).join(" ");
            none(&sanitise::text(&own, 60), Syntax::CiscoIos)
        };
    }
    if !vendor.is_empty() {
        let name = sanitise::text(device.vendor.as_deref().unwrap_or_default(), 40);
        return none(if name.is_empty() { "this vendor" } else { &name }, Syntax::CiscoIos);
    }
    (Syntax::CiscoIos, Fit::Guess("no vendor is set, so Cisco IOS is a guess".into()))
}

/// Whether someone would write a configuration for this device. An access point
/// counts only when it runs RouterOS.
pub fn is_configurable(device: &Device) -> bool {
    use DeviceType::*;
    if gear::is_cable_manager(device) {
        return false;
    }
    match device.device_type {
        Switch | Router | Firewall | WirelessController | LoadBalancer | Server | Vm => true,
        AccessPoint => default_syntax(device).0 == Syntax::RouterOs,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(kind: DeviceType, vendor: &str, model: &str) -> String {
        let mut d = Device::new(kind, 0., 0., "l".into());
        d.vendor = (!vendor.is_empty()).then(|| vendor.into());
        d.model = (!model.is_empty()).then(|| model.into());
        match default_syntax(&d) {
            (syntax, Fit::Match) => format!("{syntax:?}"),
            (_, Fit::Guess(_)) => "guess".into(),
            _ => "none".into(),
        }
    }

    #[test]
    fn the_vendor_and_model_pick_the_syntax() {
        use DeviceType::*;
        for (kind, vendor, model, want) in [
            (Switch, "Cisco", "Catalyst 9300-48P", "CiscoIos"),
            (Router, "Cisco", "ISR 4331", "CiscoIos"),
            (Router, "Cisco", "ASR 1001-X", "CiscoIos"),
            (Router, "Cisco", "ASR 9904", "none"),
            (Switch, "Cisco", "Nexus 9336C-FX2", "none"),
            (Switch, "Cisco", "N9K-C93180YC", "none"),
            (Firewall, "Cisco", "Firepower 1140", "none"),
            (Switch, "Cisco", "SG350-28", "none"),
            (Switch, "Arista", "7050SX3-48YC8", "AristaEos"),
            (Router, "Juniper", "MX204", "Junos"),
            (Switch, "", "EX4400", "Junos"),
            (Switch, "HPE Aruba", "6300M 48G", "ArubaCx"),
            (Switch, "HPE / Aruba", "", "guess"),
            (Switch, "HPE Aruba", "2930F", "none"),
            (AccessPoint, "MikroTik", "hAP", "RouterOs"),
            (Firewall, "Fortinet", "FortiGate 100F", "none"),
            (Server, "HPE", "ProLiant DL360 Gen11", "Netplan"),
            (Server, "Dell", "ESXi host", "none"),
            (Vm, "", "", "Netplan"),
            (Switch, "", "", "guess"),
        ] {
            assert_eq!(pick(kind, vendor, model), want, "{vendor} {model}");
        }
    }

    #[test]
    fn only_gear_that_takes_a_configuration_is_listed() {
        let device = |kind, vendor: &str| Device {
            vendor: Some(vendor.into()),
            ..Device::new(kind, 0., 0., "l".into())
        };
        assert!(is_configurable(&device(DeviceType::Switch, "")));
        assert!(!is_configurable(&device(DeviceType::PatchPanel, "")));
        assert!(!is_configurable(&device(DeviceType::AccessPoint, "Ubiquiti")));
        assert!(is_configurable(&device(DeviceType::AccessPoint, "MikroTik")));
    }
}
