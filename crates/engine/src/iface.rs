//! Port names and speeds in one spelling, so that "GigabitEthernet1/0/1",
//! "Gig 1/0/1" and "Gi1/0/1" are the same port everywhere.

/// The short prefix for a port-name word, such as `Gi` for `GigabitEthernet`.
pub fn short_prefix(word: &str) -> Option<&'static str> {
    Some(match word.to_ascii_lowercase().as_str() {
        "gigabitethernet" | "gigabit" | "gige" | "gig" | "gi" => "Gi",
        "tengigabitethernet" | "tengigabit" | "tengigethernet" | "tengige" | "tengig" | "ten" | "te" => "Te",
        "twogigabitethernet" | "tw" => "Tw",
        "fivegigabitethernet" | "fi" => "Fi",
        "twentyfivegige" | "twentyfivegigabitethernet" | "twe" => "Twe",
        "fortygigabitethernet" | "fortygige" | "fo" => "Fo",
        "hundredgige" | "hundredgigabitethernet" | "hu" => "Hu",
        "fastethernet" | "fas" | "fa" => "Fa",
        "ethernet" | "eth" | "et" => "Eth",
        "port-channel" | "portchannel" | "po" => "Po",
        "vlan" | "vl" => "Vl",
        "loopback" | "lo" => "Lo",
        "serial" | "se" => "Se",
        "tunnel" | "tu" => "Tu",
        "bundle-ether" | "be" => "BE",
        _ => return None,
    })
}

/// Splits `Gig 1/0/1` into its word and its number.
fn split(name: &str) -> Option<(&str, &str)> {
    let digits = name.find(|c: char| c.is_ascii_digit())?;
    let (word, number) = name.split_at(digits);
    let word = word.trim_end();
    let sound = word.starts_with(|c: char| c.is_ascii_alphabetic())
        && word.chars().all(|c| c.is_ascii_alphabetic() || c == '-')
        && number.chars().all(|c| c.is_ascii_digit() || matches!(c, '/' | '.' | ':'));
    sound.then_some((word, number))
}

/// The canonical short name of a port. Names we do not recognise, and Linux
/// names such as `eth0`, stay as written with single spaces. `None` for a blank
/// or implausibly long name.
pub fn normalize_name(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let name = raw.strip_prefix('"').and_then(|r| r.strip_suffix('"')).unwrap_or(raw).trim();
    if name.is_empty() || name.len() > 256 || name.chars().count() > 64 {
        return None;
    }
    if let Some((word, number)) = split(name) {
        if word == "eth" && !number.contains('/') {
            return Some(format!("eth{number}"));
        }
        if let Some(short) = short_prefix(word) {
            return Some(format!("{short}{number}"));
        }
    }
    Some(name.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// What to compare: equal keys mean the same port of a given device. Empty for
/// a blank name.
pub fn key(raw: &str) -> String {
    let key = normalize_name(raw).unwrap_or_default().to_lowercase();
    // Arista prints "Management1" as "Ma1".
    match split(&key) {
        Some(("management" | "ma", number)) if !number.contains(['.', ':']) => format!("ma{number}"),
        _ => key,
    }
}

/// Whether text is a port name we know, so that prose is not taken for one.
pub fn is_known_name(raw: &str) -> bool {
    split(raw.trim()).is_some_and(|(word, _)| {
        short_prefix(word).is_some()
            || ["mgmt", "management", "ma"].iter().any(|known| word.eq_ignore_ascii_case(known))
    })
}

/// VLAN interfaces, loopbacks, tunnels, port-channels and sub-interfaces: they
/// have addresses but no socket.
pub fn is_virtual(raw: &str) -> bool {
    let key = key(raw);
    let word = split(&key).map_or("", |(word, _)| word);
    let sub = raw
        .trim()
        .rsplit_once('.')
        .is_some_and(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    sub || matches!(word, "vl" | "lo" | "tu" | "po" | "be" | "nu" | "null" | "nve" | "bdi")
}

/// Out-of-band management ports, such as `mgmt0` and `Management1`.
pub fn is_management(raw: &str) -> bool {
    matches!(split(&key(raw)), Some(("mgmt" | "ma", _)))
}

/// A speed in one spelling: `1000`, `a-1000` and `1 Gbps` are all `1G`. `None`
/// for "auto" and anything else that is not a speed.
pub fn normalize_speed(raw: &str) -> Option<String> {
    let text = raw.trim().to_ascii_lowercase();
    let text = text.strip_prefix("a-").unwrap_or(&text);
    let end = text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len());
    let (number, rest) = text.split_at(end);
    let (whole, fraction) = number.split_once('.').unwrap_or((number, "0"));
    if !(1..=7).contains(&whole.len()) || !(1..=3).contains(&fraction.len()) {
        return None;
    }
    let number: f64 = number.parse().ok()?;
    let rest = rest.trim_start();
    let (factor, rest) = match rest.chars().next() {
        Some('k') => (0.001, &rest[1..]),
        Some('m') => (1., &rest[1..]),
        Some('g') => (1000., &rest[1..]),
        Some('t') => (1e6, &rest[1..]),
        _ => (1., rest),
    };
    if !matches!(rest, "" | "b" | "bps" | "bit/s" | "bits/s" | "be" | "ig" | "igabit" | "full") {
        return None;
    }
    let mbps = number * factor;
    let (value, unit) = if mbps >= 1000. { (mbps / 1000., "G") } else { (mbps, "M") };
    let value = (value * 1000.).round() / 1000.;
    (mbps > 0.).then(|| format!("{value}{unit}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_names_shorten_and_others_stay_as_written() {
        for (raw, want) in [
            ("GigabitEthernet1/0/1", "Gi1/0/1"),
            ("Gig 1/0/1", "Gi1/0/1"),
            ("gi1/0/1", "Gi1/0/1"),
            ("\"Gi1/0/1\"", "Gi1/0/1"),
            ("TenGigabitEthernet1/1/1", "Te1/1/1"),
            ("TwentyFiveGigE1/0/1", "Twe1/0/1"),
            ("TwoGigabitEthernet1/0/1", "Tw1/0/1"),
            ("FastEthernet0/1", "Fa0/1"),
            ("Ethernet1/1", "Eth1/1"),
            ("Et1", "Eth1"),
            ("port-channel10", "Po10"),
            ("Vlan10", "Vl10"),
            ("GigabitEthernet0/0.100", "Gi0/0.100"),
            ("eth0", "eth0"),
            ("ge-0/0/0", "ge-0/0/0"),
            ("uplink   to  core", "uplink to core"),
        ] {
            assert_eq!(normalize_name(raw).as_deref(), Some(want), "{raw}");
        }
        assert_eq!(normalize_name("  "), None);
        assert_eq!(normalize_name(&"x".repeat(65)), None);
        assert_eq!(key(""), "");
    }

    #[test]
    fn a_port_has_one_key_and_different_ports_differ() {
        assert_eq!(key("GIGABITETHERNET1/0/1"), key("Gi1/0/1"));
        assert_eq!(key("Management1"), key("Ma1"));
        assert_ne!(key("Gi1/0/1"), key("Gi1/0/11"));
        assert_ne!(key("Gi1/0/1"), key("Te1/0/1"));
        assert_ne!(key("Twe1/0/1"), key("Tw1/0/1"));
    }

    #[test]
    fn ports_are_told_from_prose_and_sockets_from_virtual_ports() {
        assert!(is_known_name("Gi1/0/1") && is_known_name("mgmt0") && !is_known_name("building7"));
        assert!(is_virtual("Vlan10") && is_virtual("Port-channel1") && is_virtual("Gi0/0.10"));
        assert!(!is_virtual("Gi1/0/1"));
        assert!(is_management("Management1") && !is_management("Gi1/0/1"));
    }

    #[test]
    fn speeds_have_one_spelling() {
        for (raw, want) in [
            ("a-1000", Some("1G")),
            ("1000", Some("1G")),
            ("1 Gbps", Some("1G")),
            ("10G", Some("10G")),
            ("a-10G", Some("10G")),
            ("a-100", Some("100M")),
            ("100M", Some("100M")),
            ("2500", Some("2.5G")),
            ("auto", None),
            ("", None),
            ("0", None),
            ("1.2.3", None),
            ("fast", None),
            ("5 é", None),
        ] {
            assert_eq!(normalize_speed(raw).as_deref(), want, "{raw}");
        }
    }
}
