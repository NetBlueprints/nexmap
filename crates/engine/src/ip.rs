//! IPv4 and IPv6 addresses and ranges: parsing, canonical text, membership,
//! overlap, usable hosts and occupancy.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fmt,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    str::FromStr,
};

/// Reads a bare address. Leading zeros and zone ids are refused.
pub fn parse_ip(text: &str) -> Option<IpAddr> {
    text.trim().parse().ok()
}

/// Reads an address, ignoring any `/prefix` after it.
pub fn parse_host(text: &str) -> Option<IpAddr> {
    parse_ip(strip_prefix(text))
}

/// The address part of `10.0.0.5/24`, trimmed.
pub fn strip_prefix(text: &str) -> &str {
    text.split_once('/').map_or(text, |(address, _)| address).trim()
}

/// The one spelling of an address, with any prefix dropped, so that comparing
/// text compares addresses.
pub fn canonical_ip(text: &str) -> Option<String> {
    parse_host(text).map(|ip| ip.to_string())
}

/// An address written with its prefix length, such as `10.0.0.5/24`.
pub fn parse_ip_with_prefix(text: &str) -> Option<(IpAddr, u8)> {
    let (address, prefix) = text.trim().split_once('/')?;
    let ip = parse_ip(address)?;
    if prefix.is_empty() || prefix.len() > 3 || !prefix.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // "/08" is common in IPv4 exports; an IPv6 "/064" is a typing mistake.
    if prefix.len() > if ip.is_ipv4() { 2 } else { 3 }
        || (ip.is_ipv6() && prefix.len() > 1 && prefix.starts_with('0'))
    {
        return None;
    }
    let prefix = prefix.parse().ok()?;
    (prefix <= bits(&ip)).then_some((ip, prefix))
}

/// Whether text is an acceptable device or port address: bare or with a prefix.
/// "dhcp" where an address could stand: it has one, and it may change.
pub fn is_dhcp(text: &str) -> bool {
    matches!(
        text.trim().to_ascii_lowercase().as_str(),
        "dhcp" | "by dhcp" | "dhcp client" | "dynamic" | "automatic"
    )
}

/// Whether a text is an address, with a prefix or without, or says that it comes by DHCP.
pub fn is_valid_address(text: &str) -> bool {
    // It gets one from a server, and which is not known.
    if is_dhcp(text) {
        return true;
    }
    if text.contains('/') { parse_ip_with_prefix(text).is_some() } else { parse_ip(text).is_some() }
}

/// An address as a number. Compare only within one family.
pub fn to_int(ip: IpAddr) -> u128 {
    match ip {
        IpAddr::V4(ip) => u32::from(ip).into(),
        IpAddr::V6(ip) => ip.into(),
    }
}

fn bits(ip: &IpAddr) -> u8 {
    if ip.is_ipv4() { 32 } else { 128 }
}

/// Turns a number back into an address of the same family as `like`.
fn from_int(value: u128, like: IpAddr) -> IpAddr {
    match like {
        // Values come from arithmetic inside an IPv4 range, so they fit.
        IpAddr::V4(_) => Ipv4Addr::from(u32::try_from(value).unwrap_or(u32::MAX)).into(),
        IpAddr::V6(_) => Ipv6Addr::from(value).into(),
    }
}

/// A range such as `10.0.0.0/24`. Always holds the network address, so
/// `10.0.0.37/24` and `10.0.0.0/24` are equal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Cidr {
    network: IpAddr,
    prefix: u8,
}

/// Why text is not a range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("This is not an address range. Write it like 10.0.0.0/24.")]
pub struct InvalidCidr;

impl FromStr for Cidr {
    type Err = InvalidCidr;
    fn from_str(text: &str) -> Result<Self, InvalidCidr> {
        parse_ip_with_prefix(text).and_then(|(ip, prefix)| Self::new(ip, prefix)).ok_or(InvalidCidr)
    }
}

impl fmt::Display for Cidr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.network, self.prefix)
    }
}

/// The addresses a range can give to devices, both ends included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostRange {
    pub first: IpAddr,
    pub last: IpAddr,
    pub count: u128,
}

impl HostRange {
    pub fn contains(&self, ip: IpAddr) -> bool {
        ip.is_ipv4() == self.first.is_ipv4() && self.first <= ip && ip <= self.last
    }
}

impl Cidr {
    /// The range of this size holding `ip`. `None` if the prefix is too long.
    pub fn new(ip: IpAddr, prefix: u8) -> Option<Self> {
        if prefix > bits(&ip) {
            return None;
        }
        let network = from_int(to_int(ip) & !host_mask(&ip, prefix), ip);
        Some(Self { network, prefix })
    }

    /// Reads `address/prefix`, masking the address down to the network.
    pub fn parse(text: &str) -> Option<Self> {
        text.parse().ok()
    }

    pub fn network(&self) -> IpAddr {
        self.network
    }

    pub fn prefix(&self) -> u8 {
        self.prefix
    }

    pub fn is_ipv4(&self) -> bool {
        self.network.is_ipv4()
    }

    /// The highest address in the range, reserved or not.
    pub fn last(&self) -> IpAddr {
        from_int(to_int(self.network) | host_mask(&self.network, self.prefix), self.network)
    }

    /// The broadcast address. IPv6 has none, nor do /31 and /32 (RFC 3021).
    pub fn broadcast(&self) -> Option<IpAddr> {
        (self.is_ipv4() && self.prefix <= 30).then(|| self.last())
    }

    /// The IPv4 mask, such as `255.255.255.0`.
    pub fn netmask(&self) -> Option<Ipv4Addr> {
        self.is_ipv4().then(|| Ipv4Addr::from(u32::MAX.checked_shl(32 - u32::from(self.prefix)).unwrap_or(0)))
    }

    pub fn contains(&self, ip: IpAddr) -> bool {
        Self::new(ip, self.prefix) == Some(*self)
    }

    /// Two ranges overlap exactly when the wider one holds the other's network.
    pub fn overlaps(&self, other: &Self) -> bool {
        if self.prefix <= other.prefix { self.contains(other.network) } else { other.contains(self.network) }
    }

    /// Addresses that can be given out. IPv4 loses the network and broadcast
    /// addresses, except in /31 and /32. IPv6 loses only the router anycast
    /// address, except in /127 and /128.
    pub fn hosts(&self) -> HostRange {
        let (low, high) = (to_int(self.network), to_int(self.last()));
        let (first, last) = match (self.is_ipv4(), bits(&self.network) - self.prefix) {
            (_, 0 | 1) => (low, high),
            (true, _) => (low + 1, high - 1),
            (false, _) => (low + 1, high),
        };
        HostRange {
            first: from_int(first, self.network),
            last: from_int(last, self.network),
            // Saturates only for ::/0, which already lost one address above.
            count: (last - first).saturating_add(1),
        }
    }

    /// The lowest host that is neither used nor the gateway.
    pub fn next_free_host(&self, used: &HashSet<IpAddr>, gateway: Option<IpAddr>) -> Option<IpAddr> {
        let range = self.hosts();
        // Ends after at most `used.len() + 2` steps.
        (to_int(range.first)..=to_int(range.last))
            .map(|value| from_int(value, self.network))
            .find(|ip| !used.contains(ip) && gateway != Some(*ip))
    }

    /// How full the range is. Repeated, foreign and reserved addresses do not count.
    pub fn usage(&self, used: impl IntoIterator<Item = IpAddr>, gateway: Option<IpAddr>) -> SubnetUsage {
        let range = self.hosts();
        let taken: HashSet<IpAddr> =
            used.into_iter().chain(gateway).filter(|ip| range.contains(*ip)).collect();
        let used = taken.len() as u128;
        SubnetUsage { capacity: range.count, used, free: range.count - used }
    }
}

fn host_mask(ip: &IpAddr, prefix: u8) -> u128 {
    let host_bits = u32::from(bits(ip).saturating_sub(prefix));
    1u128.checked_shl(host_bits).map_or(u128::MAX, |size| size - 1)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubnetUsage {
    pub capacity: u128,
    pub used: u128,
    pub free: u128,
}

impl SubnetUsage {
    /// The share in use, 0 to 1.
    pub fn fraction(&self) -> f64 {
        self.used as f64 / self.capacity.max(1) as f64
    }

    pub fn is_full(&self) -> bool {
        self.free == 0
    }
}

/// Hands out free hosts one after another. Gives the same answers as repeated
/// [`Cidr::next_free_host`] calls without starting over each time.
#[derive(Clone, Debug, Default)]
pub struct HostAllocator {
    used: HashSet<IpAddr>,
    /// Everything below the cursor is taken; used addresses only ever grow.
    cursors: HashMap<Cidr, u128>,
}

impl HostAllocator {
    pub fn new(used: impl IntoIterator<Item = IpAddr>) -> Self {
        Self { used: used.into_iter().collect(), cursors: HashMap::new() }
    }

    /// Marks an address as taken.
    pub fn reserve(&mut self, ip: IpAddr) {
        self.used.insert(ip);
    }

    /// Takes the next free host. The gateway is avoided in this call only.
    pub fn next(&mut self, cidr: Cidr, gateway: Option<IpAddr>) -> Option<IpAddr> {
        let range = cidr.hosts();
        let last = to_int(range.last);
        let cursor = self.cursors.entry(cidr).or_insert(to_int(range.first));
        while *cursor <= last && self.used.contains(&from_int(*cursor, cidr.network)) {
            // Only ::/0 with every address used could saturate.
            *cursor = cursor.saturating_add(1);
        }
        let free = (*cursor..=last)
            .map(|value| from_int(value, cidr.network))
            .find(|ip| gateway != Some(*ip) && !self.used.contains(ip))?;
        self.used.insert(free);
        Some(free)
    }
}

/// Finds which ranges hold an address without testing every range.
#[derive(Clone, Debug)]
pub struct CidrIndex<T> {
    /// Keyed by prefix, so a lookup costs one probe per prefix length in use.
    by_prefix: BTreeMap<u8, HashMap<Cidr, Vec<T>>>,
}

impl<T> Default for CidrIndex<T> {
    fn default() -> Self {
        Self { by_prefix: BTreeMap::new() }
    }
}

impl<T> CidrIndex<T> {
    pub fn is_empty(&self) -> bool {
        self.by_prefix.is_empty()
    }

    pub fn insert(&mut self, cidr: Cidr, value: T) {
        self.by_prefix.entry(cidr.prefix).or_default().entry(cidr).or_default().push(value);
    }

    /// Everything stored under a range holding `ip`, most specific range first.
    pub fn matches(&self, ip: IpAddr) -> impl Iterator<Item = (Cidr, &T)> {
        self.by_prefix.iter().rev().flat_map(move |(prefix, ranges)| {
            let found = Cidr::new(ip, *prefix).and_then(|cidr| ranges.get_key_value(&cidr));
            found.into_iter().flat_map(|(cidr, values)| values.iter().map(move |value| (*cidr, value)))
        })
    }

    /// The most specific match; the first inserted wins a tie.
    pub fn best(&self, ip: IpAddr) -> Option<(Cidr, &T)> {
        self.matches(ip).next()
    }
}

impl<T> FromIterator<(Cidr, T)> for CidrIndex<T> {
    fn from_iter<I: IntoIterator<Item = (Cidr, T)>>(iter: I) -> Self {
        let mut index = Self::default();
        for (cidr, value) in iter {
            index.insert(cidr, value);
        }
        index
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        parse_ip(text).unwrap()
    }

    fn cidr(text: &str) -> Cidr {
        Cidr::parse(text).unwrap()
    }

    #[test]
    fn malformed_addresses_are_refused() {
        for text in [
            "",
            "256.0.0.1",
            "1.2.3",
            "1.2.3.4.5",
            "a.b.c.d",
            "192.168.01.1",
            "2001::db8::1",
            ":",
            ":::",
            "1:2",
            "1:2:3:4:5:6:7",
            "1:2:3:4:5:6:7:8:9",
            "1::2:3:4:5:6:7:8",
            ":1:2:3:4:5:6:7",
            "1:2:3:4:5:6:7:",
            "1:::2",
            "12345::1",
            "g::1",
            "::1.2.3",
            "1.2.3.4::",
            "fe80::1%eth0",
        ] {
            assert_eq!(parse_ip(text), None, "{text}");
        }
        for text in ["0.0.0.0", "::", "1::", "1:2:3:4:5:6:7::", "64:ff9b::192.0.2.33", " 10.0.0.1 "] {
            assert!(parse_ip(text).is_some(), "{text}");
        }
    }

    #[test]
    fn every_spelling_of_an_address_has_one_canonical_form() {
        for (raw, want) in [
            ("2001:0db8:0:0:0:0:0:1", "2001:db8::1"),
            ("2001:DB8::0:1", "2001:db8::1"),
            ("2001:db8:0:0:1:0:0:1", "2001:db8::1:0:0:1"),
            ("2001:0:0:1:0:0:0:1", "2001:0:0:1::1"),
            ("2001:db8:0:1:1:1:1:1", "2001:db8:0:1:1:1:1:1"),
            ("0:0:0:0:0:0:0:0", "::"),
            ("::ffff:c000:201", "::ffff:192.0.2.1"),
            ("2001:db8::1/64", "2001:db8::1"),
            (" 10.0.0.1/24 ", "10.0.0.1"),
        ] {
            assert_eq!(canonical_ip(raw).as_deref(), Some(want), "{raw}");
        }
        assert_eq!(canonical_ip("router"), None);
    }

    #[test]
    fn prefixes_are_checked_against_the_address_family() {
        for (raw, valid) in [
            ("10.0.0.5/24", true),
            ("10.0.0.5/32", true),
            ("10.0.0.5/33", false),
            ("10.0.0.5/", false),
            ("10.0.0.5/+8", false),
            ("2001:db8::/0", true),
            ("2001:db8::1/128", true),
            ("2001:db8::1/129", false),
            ("2001:db8::1/999", false),
            ("2001:db8::1/", false),
            ("2001:db8::1/064", false),
            ("1:2/64", false),
            ("10.0.0.5", false),
        ] {
            assert_eq!(parse_ip_with_prefix(raw).is_some(), valid, "{raw}");
        }
    }

    #[test]
    fn ranges_mask_to_their_network() {
        assert_eq!(cidr("10.0.0.5/24"), cidr("10.0.0.0/24"));
        assert_eq!(cidr("10.0.0.5/24").to_string(), "10.0.0.0/24");
        assert_eq!(cidr("2001:db8::5/64").to_string(), "2001:db8::/64");
        assert_eq!(cidr("255.255.255.255/0").to_string(), "0.0.0.0/0");
        assert_eq!(cidr("10.0.0.0/20").netmask(), Some(Ipv4Addr::new(255, 255, 240, 0)));
        assert_eq!(cidr("10.0.0.0/0").netmask(), Some(Ipv4Addr::UNSPECIFIED));
    }

    #[test]
    fn membership_and_overlap() {
        assert!(cidr("10.0.0.0/24").contains(ip("10.0.0.55")));
        assert!(!cidr("10.0.0.0/24").contains(ip("10.0.1.55")));
        assert!(cidr("192.0.2.1/32").contains(ip("192.0.2.1")));
        assert!(cidr("0.0.0.0/0").contains(ip("198.51.100.8")));
        assert!(!cidr("0.0.0.0/0").contains(ip("::1")));
        assert!(cidr("2001:db8::/32").contains(ip("2001:db8:5::1")));
        assert!(cidr("10.0.0.0/16").overlaps(&cidr("10.0.1.0/24")));
        assert!(cidr("10.0.1.0/24").overlaps(&cidr("10.0.0.0/16")));
        assert!(!cidr("10.0.0.0/24").overlaps(&cidr("10.0.1.0/24")));
        assert!(!cidr("0.0.0.0/0").overlaps(&cidr("::/0")));
    }

    #[test]
    fn usable_hosts_leave_out_reserved_addresses() {
        for (range, first, last, count) in [
            ("10.0.0.0/24", "10.0.0.1", "10.0.0.254", 254),
            ("10.0.0.0/31", "10.0.0.0", "10.0.0.1", 2),
            ("10.0.0.5/32", "10.0.0.5", "10.0.0.5", 1),
            ("0.0.0.0/0", "0.0.0.1", "255.255.255.254", (1 << 32) - 2),
            ("2001:db8::/126", "2001:db8::1", "2001:db8::3", 3),
            ("::/0", "::1", "ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", u128::MAX),
        ] {
            assert_eq!(cidr(range).hosts(), HostRange { first: ip(first), last: ip(last), count }, "{range}");
        }
    }

    #[test]
    fn the_next_free_host_skips_used_addresses_and_the_gateway() {
        let used = |list: &[&str]| list.iter().filter_map(|t| parse_host(t)).collect::<HashSet<_>>();
        let next = |range: &str, list: &[&str], gateway: Option<&str>| {
            cidr(range).next_free_host(&used(list), gateway.map(ip)).map(|ip| ip.to_string())
        };
        assert_eq!(
            next("10.0.0.0/24", &["10.0.0.1/24", "10.0.0.2", "10.0.0.4"], Some("10.0.0.3")).as_deref(),
            Some("10.0.0.5")
        );
        assert_eq!(next("10.0.0.0/24", &["192.168.0.1"], None).as_deref(), Some("10.0.0.1"));
        assert_eq!(next("10.0.0.0/30", &["10.0.0.1", "10.0.0.2"], None), None);
        assert_eq!(next("10.0.0.0/31", &["10.0.0.0"], None).as_deref(), Some("10.0.0.1"));
        assert_eq!(next("2001:db8::/64", &["2001:db8::1"], None).as_deref(), Some("2001:db8::2"));
        assert_eq!(next("255.255.255.255/32", &["255.255.255.255"], None), None);
    }

    #[test]
    fn usage_counts_each_address_inside_the_range_once() {
        let used = ["10.0.0.1", "10.0.0.1", "10.0.0.2", "192.168.0.1", "10.0.0.0"].map(ip);
        let usage = cidr("10.0.0.0/24").usage(used, Some(ip("10.0.0.254")));
        assert_eq!(usage, SubnetUsage { capacity: 254, used: 3, free: 251 });
        assert!(cidr("10.0.0.0/30").usage(["10.0.0.1", "10.0.0.2"].map(ip), None).is_full());
    }

    #[test]
    fn the_allocator_matches_repeated_single_searches() {
        let ranges = ["10.0.0.0/24", "10.0.1.0/30", "10.0.2.0/31", "10.0.3.4/32"].map(cidr);
        let gateways = [None, Some("10.0.0.1"), Some("10.0.0.7"), Some("10.0.1.2"), Some("10.0.3.4")];
        let mut seed = 7u32;
        let mut random = |below: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as usize % below
        };
        for _ in 0..25 {
            let mut used: HashSet<IpAddr> =
                (0..30).map(|_| ip(&format!("10.0.{}.{}", random(4), random(12)))).collect();
            let mut allocator = HostAllocator::new(used.iter().copied());
            for _ in 0..120 {
                let range = ranges[random(ranges.len())];
                let gateway = gateways[random(gateways.len())].map(ip);
                let want = range.next_free_host(&used, gateway);
                assert_eq!(allocator.next(range, gateway), want);
                used.extend(want);
            }
        }
    }

    #[test]
    fn the_index_finds_the_most_specific_range() {
        let index: CidrIndex<&str> =
            [(cidr("10.0.0.0/8"), "wide"), (cidr("10.1.0.0/16"), "narrow"), (cidr("2001:db8::/32"), "six")]
                .into_iter()
                .collect();
        assert_eq!(index.best(ip("10.1.2.3")).unwrap().1, &"narrow");
        assert_eq!(index.matches(ip("10.1.2.3")).count(), 2);
        assert_eq!(index.best(ip("2001:db8::1")).unwrap().1, &"six");
        assert!(index.best(ip("192.0.2.1")).is_none());
    }
}
