//! Output copied from switches, routers and computers.
//!
//! One paste may hold several commands and several devices' sessions. A prompt
//! line (`core-sw1#show vlan brief`) says which device was speaking.
//! [`facts`] reads what a device says about itself, [`neighbours`] what it says
//! about others.
//!
//! Lines are clamped before any pattern sees them, totals are capped, and nothing
//! here can fail: a line that makes no sense is passed over.

pub(crate) mod facts;
pub(crate) mod neighbours;

use std::{borrow::Cow, net::IpAddr};

use nexmap_engine::ip::parse_ip;

use crate::text::pattern;

/// A command NexMap can read the output of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Command {
    CdpDetail,
    CdpBrief,
    LldpDetail,
    LldpBrief,
    Arp,
    InterfaceStatus,
    Vlans,
    IpBrief,
    MacTable,
    Inventory,
    Version,
    Config,
}

impl Command {
    /// What it holds, for a "Found: …" line.
    pub fn label(self) -> &'static str {
        match self {
            Self::CdpDetail => "CDP neighbours (detail)",
            Self::CdpBrief => "CDP neighbours",
            Self::LldpDetail => "LLDP neighbours (detail)",
            Self::LldpBrief => "LLDP neighbours",
            Self::Arp => "ARP table",
            Self::InterfaceStatus => "interface status",
            Self::Vlans => "VLANs",
            Self::IpBrief => "interface addresses",
            Self::MacTable => "MAC address table",
            Self::Inventory => "inventory",
            Self::Version => "version",
            Self::Config => "configuration",
        }
    }

    /// The command as it is typed.
    pub fn typed(self) -> &'static str {
        match self {
            Self::CdpDetail => "show cdp neighbors detail",
            Self::CdpBrief => "show cdp neighbors",
            Self::LldpDetail => "show lldp neighbors detail",
            Self::LldpBrief => "show lldp neighbors",
            Self::Arp => "show ip arp",
            Self::InterfaceStatus => "show interfaces status",
            Self::Vlans => "show vlan brief",
            Self::IpBrief => "show ip interface brief",
            Self::MacTable => "show mac address-table",
            Self::Inventory => "show inventory",
            Self::Version => "show version",
            Self::Config => "running-config",
        }
    }
}

/// What a device is called when the paste does not say.
pub const NAMELESS: &str = "This device";

/// Longest line looked at. Real ones are far shorter.
const MAX_LINE: usize = 4_000;

/// Lines ended the Unix, Windows or old terminal way.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n').flat_map(|line| line.strip_suffix('\r').unwrap_or(line).split('\r'))
}

/// Clamps a line and drops control characters and pager prompts.
fn clean(line: &str) -> Cow<'_, str> {
    let line = crate::text::clip(line, MAX_LINE);
    let noise = |c: char| c.is_control() && c != '\t';
    if !line.contains("--More--") && !line.contains(noise) {
        return Cow::Borrowed(line);
    }
    Cow::Owned(line.replace("--More--", "").replace(noise, ""))
}

fn unquote(text: &str) -> &str {
    let text = text.trim();
    text.strip_prefix('"').and_then(|t| t.strip_suffix('"')).unwrap_or(text).trim()
}

/// An IPv4 address that belongs to something.
fn address(text: &str) -> Option<String> {
    match parse_ip(text)? {
        IpAddr::V4(ip) if !ip.is_unspecified() => Some(ip.to_string()),
        _ => None,
    }
}

/// A MAC address as `aa:bb:cc:00:11:22`, from any of the usual spellings,
/// including the short one macOS prints.
fn mac(text: &str) -> Option<String> {
    let text = text.trim();
    let hex = |part: &str| part.bytes().all(|b| b.is_ascii_hexdigit());
    let dotted: Vec<&str> = text.split('.').take(4).collect();
    let pairs: Vec<Cow<'_, str>> = if dotted.len() == 3 {
        if !dotted.iter().all(|p| p.len() == 4 && hex(p)) {
            return None;
        }
        dotted.iter().flat_map(|p| [Cow::Borrowed(&p[..2]), Cow::Borrowed(&p[2..])]).collect()
    } else {
        let parts: Vec<&str> = text.split([':', '-']).take(7).collect();
        if parts.len() != 6 || !parts.iter().all(|p| matches!(p.len(), 1 | 2) && hex(p)) {
            return None;
        }
        parts.iter().map(|p| Cow::Owned(format!("{p:0>2}"))).collect()
    };
    Some(pairs.join(":").to_ascii_lowercase())
}

/// Group, broadcast and all-zero addresses never belong to one host.
fn is_host_mac(mac: &str) -> bool {
    let first = mac.get(..2).and_then(|pair| u8::from_str_radix(pair, 16).ok());
    mac != "00:00:00:00:00:00" && first.is_some_and(|byte| byte & 1 == 0)
}

/// `sw1.corp.example` as `sw1`. Addresses and dotted MACs stay whole.
pub(crate) fn short_name(name: &str) -> &str {
    if parse_ip(name).is_some() || mac(name).is_some() {
        return name;
    }
    match name.find('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    }
}

/// Whether two names are one device. Case never matters, and a domain only does
/// when both names carry one.
pub(crate) fn same_host(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim(), b.trim());
    let (short_a, short_b) = (short_name(a), short_name(b));
    crate::text::same_text(a, b)
        || (crate::text::same_text(short_a, short_b)
            && (short_a.len() == a.len() || short_b.len() == b.len()))
}

struct Prompt<'a> {
    host: &'a str,
    command: &'a str,
    /// Configuration mode: whatever is typed there is configuration.
    config: bool,
}

pattern! {
    PROMPT = r"^(?:[A-Za-z0-9_.-]+@)?([A-Za-z0-9][A-Za-z0-9_-]*(?:\.[A-Za-z0-9_-]+)*)(?::[^\s#>$]*)?(\([^)\s]+\))?([#>$])\s*(.*)$";
    COMMAND = r"(?i)^(?:do\s+)?(?:sh(?:o|ow)?\b|arp\b|ip\b|ifconfig\b|lldpctl\b|display\b|get\b|term(?:inal)?\b|en(?:able)?\b|conf|exit|logout|end\b|ping\b|traceroute\b|cli\b|set\b|screen-length|write\b|copy\b|cdpr?\b)";

    /* Settings that carry a password, key or community. */
    SECRET_LINE = r"(?i)^\s*(?:no\s+)?(?:enable\s+(?:secret|password|algorithm)|username\s|password\s|passwd\s|secret\s|snmp-server\s+(?:community|user|host)|snmp\s|key(?:-string|chain)?\s|pre-shared-key|crypto\s|certificate\s|(?:tacacs|radius)\S*\s|aaa\s|wpa-psk|passphrase|ip\s+(?:ssh|http)\s|ntp\s+authentication|authentication\s|.*\b(?:md5|key|secret|password|encrypted)\s+(?:0|[4-9])\s+\S)";
    SECRET_VALUE = r"(?i)\b(?:password|passwd|pwd|psk|passphrase|secret|community)\s*(?:[:=]|\bis\b)\s*\S|\b(?:password|passwd|pwd|psk)\s+\S|\b(?:secret|key|md5)\s+(?:0|[4-9])\s+[0-9A-Za-z$./]{8,}";
}

/// A shell or device prompt, with or without a command after it.
///
/// The command must look like one, so that "costs US$5" does not name a device.
fn prompt(line: &str) -> Option<Prompt<'_>> {
    let found = PROMPT.captures(line)?;
    let host = found.get(1)?.as_str();
    let sign = found.get(3)?.as_str();
    let command = found.get(4)?.as_str().trim();
    let config =
        sign == "#" && found.get(2).is_some_and(|m| m.as_str().to_ascii_lowercase().starts_with("(conf"));
    let fits = if command.is_empty() { sign != "$" } else { config || COMMAND.is_match(command) };
    ((2..=253).contains(&host.len()) && fits).then_some(Prompt { host, command, config })
}

/// Whether a line is a setting that holds a secret. Such lines are dropped before
/// anything else looks at them.
fn holds_secret(line: &str) -> bool {
    SECRET_LINE.is_match(line)
}

/// Whether free text, such as a port description, has a password written in it.
fn mentions_secret(text: &str) -> bool {
    SECRET_VALUE.is_match(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_are_told_from_prose() {
        let host = |line: &str| prompt(line).map(|p| p.host.to_owned());
        assert_eq!(host("core-sw1#show cdp neighbors").as_deref(), Some("core-sw1"));
        assert_eq!(host("admin@box:~$ arp -a").as_deref(), Some("box"));
        assert_eq!(host("leaf1>").as_deref(), Some("leaf1"));
        assert!(prompt("sw9(config-if)#anything at all").unwrap().config);
        assert_eq!(host("costs US$5"), None);
        assert_eq!(host("Nothing here > really"), None);
    }

    #[test]
    fn mac_addresses_have_one_spelling() {
        assert_eq!(mac("aabb.CC00.0001").as_deref(), Some("aa:bb:cc:00:00:01"));
        assert_eq!(mac("aa-bb-cc-dd-ee-01").as_deref(), Some("aa:bb:cc:dd:ee:01"));
        assert_eq!(mac("a0:b:c:d:e:f").as_deref(), Some("a0:0b:0c:0d:0e:0f"));
        for bad in ["", "10.0.0.1", "aabb.ccdd", "a:b:c:d:e:f:0", "zz:0:0:0:0:0", "\u{e9}\u{e9}.aabb.ccdd"] {
            assert_eq!(mac(bad), None, "{bad}");
        }
        assert!(is_host_mac("aa:bb:cc:00:00:01"));
        assert!(!is_host_mac("ff:ff:ff:ff:ff:ff") && !is_host_mac("01:00:5e:00:00:fb"));
    }

    #[test]
    fn a_domain_only_matters_when_both_names_have_one() {
        assert!(same_host("sw1", "SW1"));
        assert!(same_host("sw1", "sw1.corp.example"));
        assert!(!same_host("sw1.a.example", "sw1.b.example"));
        assert!(!same_host("10.0.0.1", "10.0.0.2"));
        assert!(!same_host("sw1", "sw10"));
    }

    #[test]
    fn every_line_ending_splits_lines() {
        assert_eq!(lines("a\r\nb\rc\nd").collect::<Vec<_>>(), ["a", "b", "c", "d"]);
        assert_eq!(clean(" --More-- \u{8}\u{8}Device ID: x"), "  Device ID: x");
    }

    #[test]
    fn settings_with_secrets_are_spotted() {
        for line in [
            "enable secret 9 $9$abc",
            "username admin privilege 15 secret 9 $9$abc",
            "snmp-server community s3cret RO",
            " password 7 0822455D0A16",
            " ip ospf message-digest-key 1 md5 7 0822455D0A16",
            " key-string hidden",
            "tacacs-server key hidden",
        ] {
            assert!(holds_secret(line), "{line}");
        }
        for line in
            ["hostname sw1", " description Reception PC", " switchport access vlan 10", "System Name: sw1"]
        {
            assert!(!holds_secret(line), "{line}");
        }
        assert!(mentions_secret("AP, password hunter2"));
        assert!(!mentions_secret("Secret lab printer"));
    }
}
