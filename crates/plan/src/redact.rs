//! A copy of a design that is safe to show an outsider: the same shape, none of
//! the identity.
//!
//! The copy is built from an allow list. Anything not named here, such as free text
//! or a field added next year, is simply never copied. Ids are new too, so the copy
//! cannot be matched to the original.
//!
//! Addresses stay consistent. Whatever shared a subnet still does, gateways still
//! match and duplicates are still duplicates, so the copy checks like the original.
//!
//! What is made up is never what somebody really has, not even by chance: see [`Real`].

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    hash::{BuildHasher, RandomState},
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    sync::Arc,
};

use nexmap_engine::{
    fit::{CONNECTORS, Module},
    ip::{Cidr, CidrIndex, parse_ip, parse_ip_with_prefix},
};
use nexmap_model::*;
use serde_json::Value;

use crate::text::type_label;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RedactOptions {
    /// Keep makers and models, and what is built in. They say what the gear is, but also which bugs
    /// it has. Only words in one of the two lists below stay, as anything can be written there:
    /// "NAS (Anna)" cannot be told from a model.
    pub keep_hardware: bool,
    /// Names of makers and models that everybody knows, in small letters.
    pub known: Arc<HashSet<String>>,
    /// Others that somebody looked at and wants to keep, in small letters.
    pub chosen: BTreeSet<String>,
    /// Keep plans of floors, without their pictures: the shape of the rooms, and where
    /// things stand. That shows where the cameras are, and where they are not.
    pub keep_floor_plans: bool,
    /// Keep the pictures under them as well. They may have names and addresses drawn in. One
    /// that reaches over the edge of its plan is left out all the same, as nobody sees what is
    /// there: cut it first.
    pub keep_floor_pictures: bool,
}

/// What was left out altogether.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dropped {
    pub notes: usize,
    pub pictures: usize,
    /// Objects from a newer version, which could contain anything.
    pub unknown: usize,
    pub rules: usize,
    /// What runs on the machines says more about somebody than the machines do.
    pub services: usize,
    /// Machines within machines.
    pub hosts: usize,
    pub people: usize,
    pub floor_plans: usize,
    /// Pictures of plans that stay without them.
    pub floor_pictures: usize,
    /// Stock, and lines of one's own in the parts list.
    pub purchases: usize,
    /// Lists of VLANs in the words of whoever wrote them.
    pub vlan_lists: usize,
    /// Addresses in ranges so full that no other was left for them.
    pub addresses: usize,
}

/// Words about the gear that are not in [`RedactOptions::known`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unknown {
    pub text: String,
    /// What it seems to hold, such as "an address".
    pub tells: Option<&'static str>,
}

pub struct Redacted {
    pub document: Document,
    /// New device names by their old ids, for showing what became what.
    pub names: HashMap<Id, String>,
    pub dropped: Dropped,
    /// Each once, in their order, also those that were chosen.
    pub unknown: Vec<Unknown>,
}

/// Ranges that hold all private addresses of a kind, or all that are for examples. Whoever writes
/// one of them, or a wider one, says nothing about a network.
const EVERYWHERE: [(IpAddr, u8); 9] = [
    (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 0)), 8),
    (IpAddr::V4(Ipv4Addr::new(100, 64, 0, 0)), 10),
    (IpAddr::V4(Ipv4Addr::new(127, 0, 0, 0)), 8),
    (IpAddr::V4(Ipv4Addr::new(169, 254, 0, 0)), 16),
    (IpAddr::V4(Ipv4Addr::new(172, 16, 0, 0)), 12),
    (IpAddr::V4(Ipv4Addr::new(192, 168, 0, 0)), 16),
    (IpAddr::V6(Ipv6Addr::new(0xfd00, 0, 0, 0, 0, 0, 0, 0)), 8),
    (IpAddr::V6(Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 0)), 64),
    (IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 0)), 32),
];

/// This machine, any machine, a first router: the same in every network, so they stay.
fn means_the_same(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            ip.is_unspecified()
                || ip == Ipv4Addr::LOCALHOST
                || matches!(ip.octets(), [224, 0, 0, _] | [255, ..])
        }
        IpAddr::V6(ip) => {
            ip.is_unspecified() || ip.is_loopback() || ip == Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 1)
        }
    }
}

/// What the design really has, wherever it is written, notes included. Nothing that is made up for
/// the copy may be one of it.
#[derive(Default)]
pub(crate) struct Real {
    /// Every text, in small letters.
    texts: HashSet<String>,
    /// Those that say whose gear it is, and what they are.
    owners: Vec<(String, &'static str)>,
    hosts: HashSet<IpAddr>,
    ranges: HashSet<Cidr>,
}

impl Real {
    fn of(doc: &Document) -> Self {
        let mut it = Self::default();
        // Pictures are long, and are not read.
        let mut doc = doc.clone();
        doc.assets = Default::default();
        if let Ok(all) = serde_json::to_value(&doc) {
            it.read(&all, "");
        }
        let names = doc.people.iter().map(|p| &p.name).chain([&doc.project.name]);
        it.owners.extend(names.map(|name| (word(name), "a name")));
        // "NAS (Anna)" is about Anna Field.
        let people = doc.people.iter().map(|p| p.name.clone()).chain([doc.logos().organisation]);
        for name in people {
            let words = name.split(|c: char| !c.is_alphanumeric());
            it.owners.extend(words.map(|own| (word(own), "a name")));
        }
        // A host is known by the first part of its name too.
        let hosts = doc.devices.iter().flat_map(|d| [Some(&d.name), d.hostname.as_ref()]).flatten();
        let first = |name: &String| name.split_once('.').map(|(first, _)| first.to_owned());
        it.owners.extend(
            hosts
                .flat_map(|n| [Some(n.clone()), first(n)])
                .flatten()
                .map(|n| (word(&n), "the name of a device")),
        );
        let places = doc.locations.iter().map(|l| &l.name).chain(doc.racks.iter().map(|r| &r.name));
        it.owners.extend(places.map(|name| (word(name), "the name of a place")));
        it.owners.retain(|(own, _)| own.chars().count() > 2);
        it
    }

    fn read(&mut self, value: &Value, field: &str) {
        match value {
            Value::Array(items) => items.iter().for_each(|v| self.read(v, field)),
            Value::Object(map) => map.iter().for_each(|(field, v)| self.read(v, field)),
            Value::String(text) if !text.starts_with("data:") => {
                for (ip, prefix) in addresses(text) {
                    self.add(ip, prefix);
                }
                let what = match field {
                    "serial" => Some("a serial number"),
                    "assetTag" => Some("an asset tag"),
                    "circuitId" => Some("a circuit number"),
                    "owner" | "organisation" | "contact" => Some("a name"),
                    _ => None,
                };
                self.owners.extend(what.map(|what| (word(text), what)));
                self.texts.insert(word(text));
            }
            _ => {}
        }
    }

    fn add(&mut self, ip: IpAddr, prefix: Option<u8>) {
        let range = prefix.and_then(|prefix| Cidr::new(ip, prefix));
        if range.is_none_or(|r| r.network() != ip) && !means_the_same(ip) {
            self.hosts.insert(ip);
        }
        let general =
            |r: &Cidr| EVERYWHERE.iter().any(|(ip, prefix)| r.prefix() <= *prefix && r.contains(*ip));
        self.ranges.extend(range.filter(|r| !general(r)));
    }

    /// Whether an address or a range is one that the design has.
    fn has(&self, ip: IpAddr, prefix: Option<u8>) -> bool {
        let range = prefix.and_then(|prefix| Cidr::new(ip, prefix));
        range.is_some_and(|r| self.ranges.contains(&r))
            || (range.is_none_or(|r| r.network() != ip) && self.hosts.contains(&ip))
    }

    /// What words about gear hold beside what gear it is, as far as that can be told.
    fn tells(&self, text: &str) -> Option<&'static str> {
        let lower = word(text);
        let whole = |own: &str| {
            let ends = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
            lower.match_indices(own).any(|(at, _)| {
                ends(lower[..at].chars().last()) && ends(lower[at + own.len()..].chars().next())
            })
        };
        let parts = || text.split_whitespace();
        if addresses(text).next().is_some() || parts().any(is_hardware_address) {
            Some("an address")
        } else if text.contains('@') {
            Some("an e-mail address")
        } else if parts().any(is_page) {
            Some("a web address")
        } else if let Some((_, what)) = self.owners.iter().find(|(own, _)| whole(own)) {
            Some(what)
        } else {
            has_long_number(text).then_some("a long number")
        }
    }
}

fn word(text: &str) -> String {
    text.trim().to_lowercase()
}

/// Addresses and ranges in a text, wherever they stand in it.
fn addresses(text: &str) -> impl Iterator<Item = (IpAddr, Option<u8>)> {
    let part = |c: char| c.is_ascii_hexdigit() || matches!(c, '.' | ':' | '/');
    text.split(move |c| !part(c)).filter(|t| t.contains(['.', ':'])).filter_map(|token| {
        let read = |t: &str| {
            parse_ip(t).map(|ip| (ip, None)).or_else(|| parse_ip_with_prefix(t).map(|(ip, n)| (ip, Some(n))))
        };
        let token = token.trim_end_matches(['.', '/']);
        // "fe10.0.0.1" and "10.0.0.1:443" are one as well.
        let own = token.trim_start_matches(|c: char| !c.is_ascii_digit());
        let bare = own.split([':', '/']).next().unwrap_or(own);
        read(token).or_else(|| read(token.trim_end_matches(':'))).or_else(|| read(own)).or_else(|| read(bare))
    })
}

/// A MAC address in any of the ways to write one.
fn is_hardware_address(text: &str) -> bool {
    let text = text.trim_matches(|c: char| !c.is_ascii_hexdigit());
    let parts: Vec<&str> = text.split([':', '-', '.']).collect();
    let hex = |long: usize| parts.iter().all(|p| p.len() == long && p.bytes().all(|b| b.is_ascii_hexdigit()));
    matches!(parts.len(), 6 | 8) && hex(2)
        || matches!(parts.len(), 3 | 4) && hex(4)
        || parts.len() == 1 && hex(12)
}

/// An address on the web or the name of a host.
fn is_page(text: &str) -> bool {
    let text = text.trim_matches(|c: char| !c.is_alphanumeric());
    let host = text.split(['/', ':']).next().unwrap_or(text);
    let named = host.rsplit_once('.').is_some_and(|(before, last)| {
        before.ends_with(char::is_alphanumeric) && last.len() > 1 && last.chars().all(char::is_alphabetic)
    });
    text.contains("://") || named
}

/// A number to call or to order by, also with spaces or dashes in it. "C9300-48P" has none.
fn has_long_number(text: &str) -> bool {
    let (mut run, mut all, mut gap) = (0, 0, 0);
    text.chars().any(|c| {
        if c.is_ascii_digit() {
            (run, all, gap) = (run + 1, all + 1, 0);
        } else {
            (run, gap) = (0, gap + 1);
            if gap > 2 || !matches!(c, ' ' | '-' | '/' | '.' | '(' | ')') {
                all = 0;
            }
        }
        run > 5 || all > 7
    })
}

/// Replaces addresses so that every "is inside this range" stays true.
///
/// Each bit is flipped or not depending on a secret and on the bits before it, so
/// addresses that start the same still do. The secret is random, lives only as long
/// as the mapper, and is never stored.
pub struct AddressMapper {
    secret: RandomState,
    /// Public first octets given out so far, and those still free, shuffled.
    octets: HashMap<u8, u8>,
    free: Vec<u8>,
    /// The ranges that begin within a last octet, by the three before it: where in them they begin, and
    /// how many addresses they have. An address stays in the smallest range that it is in.
    small: HashMap<u32, Vec<(u32, u32)>>,
    /// The ranges within a /64.
    small_v6: CidrIndex<()>,
    /// What was settled about a bit so that nothing real is drawn: how many bits are before it,
    /// and which.
    settled: HashMap<(u32, u32), bool>,
}

impl AddressMapper {
    pub fn new(ranges: impl IntoIterator<Item = Cidr>) -> Self {
        let secret = RandomState::new();
        // Never an octet with a private or special range in it.
        let mut free: Vec<u8> = (1..224).filter(|o| !matches!(o, 10 | 100 | 127 | 169 | 172 | 192)).collect();
        free.sort_by_cached_key(|o| secret.hash_one(("octet", o)));
        let (mut small, mut small_v6) = (HashMap::<u32, Vec<_>>::new(), CidrIndex::default());
        let mut known = HashSet::new();
        for range in ranges.into_iter().filter(|r| known.insert((r.network(), r.prefix()))) {
            match (range.network(), range.prefix()) {
                (IpAddr::V4(net), prefix @ 25..32) => {
                    let net = u32::from(net);
                    small.entry(net >> 8).or_default().push((net & 0xff, 1 << (32 - prefix)));
                }
                (IpAddr::V6(_), 65..128) => small_v6.insert(range, ()),
                _ => {}
            }
        }
        Self { secret, octets: HashMap::new(), free, small, small_v6, settled: HashMap::new() }
    }

    /// Draws until nothing that the design has comes out. IPv4 takes care of itself, and there is
    /// more than enough room in IPv6.
    fn apart_from(doc: &Document, real: &Real) -> Self {
        let mut it = Self::of(doc);
        for _ in 0..50 {
            it.keep_apart(real);
            let hosts = real.hosts.iter().map(|ip| (*ip, None));
            let mut all = hosts.chain(real.ranges.iter().map(|r| (r.network(), Some(r.prefix()))));
            if !all.any(|(ip, prefix)| ip.is_ipv6() && real.has(it.map_ip(ip), prefix)) {
                break;
            }
            it = Self::of(doc);
        }
        it
    }

    /// Settles the bits of private IPv4 so that no /24 becomes one that is in use, and no range
    /// another one. All in such a range is new then. Where a range is too full, chance decides.
    fn keep_apart(&mut self, real: &Real) {
        // Every start of what is in use, and whether it is a range or a /24 itself.
        let mut used: HashMap<(u32, u32), bool> = HashMap::new();
        let mut kinds = HashSet::new();
        let hosts = real.hosts.iter().map(|ip| (*ip, 24));
        for (ip, prefix) in
            hosts.chain(real.ranges.iter().map(|r| (r.network(), u32::from(r.prefix().min(24)))))
        {
            let IpAddr::V4(ip) = ip else { continue };
            let bits = u32::from(ip);
            match kept_bits(ip) {
                0 => self.free.retain(|octet| *octet != ip.octets()[0]),
                kept => {
                    kinds.insert((kept, bits >> (32 - kept)));
                    for n in kept..=prefix {
                        *used.entry((n, bits >> (32 - n))).or_default() |= n == prefix && n > kept;
                    }
                }
            }
        }
        for (kept, start) in kinds {
            self.settle(&used, &mut HashSet::new(), kept, start, start);
        }
    }

    /// Finds how what starts with `from` can become what starts with `to`, both `n` bits long.
    fn settle(
        &mut self,
        used: &HashMap<(u32, u32), bool>,
        hopeless: &mut HashSet<(u32, u32, u32)>,
        n: u32,
        from: u32,
        to: u32,
    ) -> bool {
        let (Some(a), Some(b)) = (used.get(&(n, from)), used.get(&(n, to))) else { return true };
        if (*a && *b) || hopeless.contains(&(n, from, to)) {
            return false;
        }
        if n == 24 {
            return true;
        }
        let first = self.turns(32, n, from.into());
        for turn in [first, !first] {
            let side = |bit: u32| (from << 1 | bit, to << 1 | (bit ^ u32::from(turn)));
            let ([a, b], [c, d]) = (<[u32; 2]>::from(side(0)), <[u32; 2]>::from(side(1)));
            if self.settle(used, hopeless, n + 1, a, b) && self.settle(used, hopeless, n + 1, c, d) {
                self.settled.insert((n, from), turn);
                return true;
            }
        }
        hopeless.insert((n, from, to));
        false
    }

    /// For the addresses of a design: its subnets, and what its ports say of theirs.
    fn of(doc: &Document) -> Self {
        let ports = doc.devices.iter().flat_map(|d| d.interfaces.iter().filter_map(|p| p.ip.as_deref()));
        let own = doc.devices.iter().filter_map(|d| d.management_ip.as_deref());
        let subnets = doc.subnets.iter().map(|s| s.cidr.as_str());
        let range = |text: &str| parse_ip_with_prefix(text).and_then(|(ip, prefix)| Cidr::new(ip, prefix));
        Self::new(subnets.chain(ports).chain(own).filter(|t| t.contains('/')).filter_map(range))
    }

    /// Maps an address, address with prefix, or range. `None` when it is not one.
    pub fn map(&mut self, text: &str) -> Option<String> {
        if !text.contains('/') {
            return parse_ip(text).map(|ip| self.map_ip(ip).to_string());
        }
        let (ip, prefix) = parse_ip_with_prefix(text)?;
        let range = Cidr::new(ip, prefix)?;
        if ip.is_ipv4() && prefix < 8 {
            // Wider than the part of an address that is replaced as a whole.
            let base = if ip.is_unspecified() { ip } else { Ipv4Addr::new(10, 0, 0, 0).into() };
            return Some(format!("{base}/{prefix}"));
        }
        let mapped = self.map_ip(ip);
        let shown = if range.network() == ip { Cidr::new(mapped, prefix)?.network() } else { mapped };
        Some(format!("{shown}/{prefix}"))
    }

    fn map_ip(&mut self, ip: IpAddr) -> IpAddr {
        match ip {
            IpAddr::V4(ip) => self.map_v4(ip).into(),
            IpAddr::V6(ip) => self.map_v6(ip).into(),
        }
    }

    /// Flips bits `from..until`, counted from the top of `value`'s `width` bits.
    fn flip(&self, value: u128, width: u32, from: u32, until: u32) -> u128 {
        (from..until).fold(value, |out, bit| {
            // The original's leading bits, so equal starts are treated equally.
            let before = value.checked_shr(width - bit).unwrap_or(0);
            out ^ (u128::from(self.turns(width, bit, before)) << (width - 1 - bit))
        })
    }

    /// Whether the bit after these is turned over.
    fn turns(&self, width: u32, bit: u32, before: u128) -> bool {
        let settled = u32::try_from(before).ok().filter(|_| width == 32);
        settled
            .and_then(|before| self.settled.get(&(bit, before)).copied())
            .unwrap_or_else(|| self.secret.hash_one((width, bit, before)) & 1 == 1)
    }

    fn map_v4(&mut self, ip: Ipv4Addr) -> Ipv4Addr {
        if means_the_same(ip.into()) {
            return ip;
        }
        let kept = kept_bits(ip);
        let mapped = self.flip(u32::from(ip).into(), 32, kept.max(8), 24) as u32;
        let mut octets = Ipv4Addr::from(mapped).octets();
        octets[3] = self.last_octet(ip);
        if kept == 0 {
            octets[0] = self.public_octet(octets[0]);
        }
        octets.into()
    }

    /// Another number in the same range. The first and the last of a range mean the range itself,
    /// so they stay, and nothing else becomes one.
    fn last_octet(&self, ip: Ipv4Addr) -> u8 {
        let (block, own) = (u32::from(ip) >> 8, u32::from(ip) & 0xff);
        let small = self.small.get(&block).map_or(&[][..], Vec::as_slice);
        let inmost = |n: u32| {
            let around = small.iter().filter(|(from, size)| (*from..from + size).contains(&n));
            around.min_by_key(|(_, size)| *size).copied().unwrap_or((0, 256))
        };
        let (from, size) = inmost(own);
        // Two at the ends of one line are all the range there is.
        let means_it = |n: u32| size > 2 && (n == from || n == from + size - 1);
        let hosts: Vec<u32> =
            (from..from + size).filter(|n| inmost(*n) == (from, size) && !means_it(*n)).collect();
        let Some(at) = hosts.iter().position(|n| *n == own) else { return own as u8 };
        let mut others = hosts;
        others.sort_by_cached_key(|n| self.secret.hash_one(("host", block, n)));
        others[at] as u8
    }

    fn public_octet(&mut self, octet: u8) -> u8 {
        *self.octets.entry(octet).or_insert_with(|| self.free.pop().unwrap_or(octet))
    }

    /// Another ending in the same range. How long it is stays, by 16 bits each, so that a short one is
    /// still easy to read. The ending 0 means the range itself, so it stays, and nothing else becomes
    /// it. Nothing gets into a smaller range either.
    fn ending(&self, ip: Ipv6Addr) -> Ipv6Addr {
        let bits = u128::from(ip);
        let inmost = |bits: u128| {
            self.small_v6.best(Ipv6Addr::from(bits).into()).map_or(64, |(range, _)| u32::from(range.prefix()))
        };
        let prefix = inmost(bits);
        let room = 128 - prefix;
        let start = bits >> room << room;
        let own = bits ^ start;
        if own == 0 || means_the_same(ip.into()) {
            return ip;
        }
        let long = (128 - own.leading_zeros()).next_multiple_of(16).min(room);
        let least = if long > 16 { 1 << ((long - 1) / 16 * 16) } else { 1 };
        let fits = |own: u128| {
            let new = start | own;
            own >= least && !means_the_same(Ipv6Addr::from(new).into()) && inmost(new) == prefix
        };
        // One becomes another each time, and never two the same, so this comes to one that fits.
        let mut new = self.mixed(own, start, prefix, long);
        while !fits(new) {
            new = self.mixed(new, start, prefix, long);
        }
        Ipv6Addr::from(start | new)
    }

    /// Mixes the two halves of a number of `long` bits with each other, which never makes one of two.
    fn mixed(&self, number: u128, start: u128, prefix: u32, long: u32) -> u128 {
        let low = long.div_ceil(2);
        let (mut a, mut b) = (number >> low, number & ((1 << low) - 1));
        let drawn = |round: u32, half: u128, bits: u32| {
            u128::from(self.secret.hash_one(("ending", start, prefix, long, round, half))) & ((1 << bits) - 1)
        };
        for round in 0..4 {
            a ^= drawn(2 * round, b, long - low);
            b ^= drawn(2 * round + 1, a, low);
        }
        a << low | b
    }

    /// Replaces where the smaller ranges begin that an address is in. The zeros after the start of a
    /// range stay, so that the range itself does not become an address in it.
    fn starts(&self, bits: u128) -> u128 {
        let ranges = self.small_v6.matches(Ipv6Addr::from(bits).into());
        let begin: Vec<u32> = ranges.map(|(range, _)| range.prefix().into()).chain([64]).collect();
        (65..128).fold(bits, |out, bit| {
            // The smallest range that is told by the bits before this one.
            let from = begin.iter().find(|begin| **begin <= bit).copied().unwrap_or(64);
            let before = bits >> (128 - bit);
            let begun = before & ((1 << (bit - from)) - 1) != 0;
            out ^ (u128::from(begun && self.turns(128, bit, before)) << (127 - bit))
        })
    }

    fn map_v6(&self, ip: Ipv6Addr) -> Ipv6Addr {
        if means_the_same(ip.into()) {
            return ip;
        }
        let link_local = ip.is_unicast_link_local();
        let local = link_local || ip.is_unique_local();
        let bits = u128::from(self.ending(ip));
        // All of fe80::/64 starts the same for everybody.
        let kept = match link_local {
            true if (bits >> 64) & 0xffff_ffff_ffff == 0 => 64,
            true => 16,
            false if local => 8,
            false => 0,
        };
        let mapped = self.flip(bits, 128, kept, 64);
        let mapped = mapped >> 64 << 64 | u128::from(self.starts(bits) as u64);
        if local {
            return mapped.into();
        }
        // The rest goes into the documentation range, 2001:db8::/32.
        ((mapped & (u128::MAX >> 32)) | (0x2001_0db8 << 96)).into()
    }
}

/// How much of the start of an IPv4 address says only what kind it is. A public one is 0.
fn kept_bits(ip: Ipv4Addr) -> u32 {
    match ip.octets() {
        [172, 16..32, ..] => 12,
        [192, 168, ..] | [169, 254, ..] => 16,
        [100, 64..128, ..] => 10,
        [0 | 10 | 127 | 224.., ..] => 8,
        _ => 0,
    }
}

/// Numbers things of one kind, "Switch 1", "Switch 2", without a name that somebody gave.
struct Names<'a> {
    last: HashMap<String, usize>,
    real: &'a Real,
}

impl Names<'_> {
    fn next(&mut self, kind: &str) -> String {
        let n = self.last.entry(kind.to_owned()).or_insert(0);
        loop {
            *n += 1;
            let name = format!("{kind} {n}");
            if !self.real.texts.contains(&word(&name)) {
                return name;
            }
        }
    }
}

/// New ids for old ones. Asking for one that was never given out finds nothing, so
/// a reference to something that is gone is dropped.
#[derive(Default)]
pub(crate) struct Ids {
    new: HashMap<Id, Id>,
    /// Numbers instead of ids that nobody can guess, so that the same design makes the same file.
    numbered: bool,
}

impl Ids {
    pub fn numbered() -> Self {
        Self { numbered: true, ..Self::default() }
    }

    pub fn add(&mut self, id: &Id) -> Id {
        let next = self.new.len() + 1;
        let new = || if self.numbered { format!("n{next}").into() } else { Id::new() };
        self.new.entry(id.clone()).or_insert_with(new).clone()
    }

    pub fn get(&self, id: &Id) -> Option<Id> {
        self.new.get(id).cloned()
    }

    fn opt(&self, id: &Option<Id>) -> Option<Id> {
        self.get(id.as_ref()?)
    }
}

/// Makes the safe copy.
pub fn redact(doc: &Document, options: RedactOptions) -> Redacted {
    let real = Real::of(doc);
    let mut addresses = AddressMapper::apart_from(doc, &real);
    let mut lost = 0;
    let mut out = copy(doc, options, &mut Ids::default(), &real, |text, _| {
        let new = addresses.map(text.as_deref()?)?;
        let is_real = self::addresses(&new).any(|(ip, prefix)| real.has(ip, prefix));
        lost += usize::from(is_real);
        (!is_real).then_some(new)
    });
    out.dropped.addresses = lost;
    out
}

/// Where an address stands.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum In {
    Field,
    /// Somebody calls a port by it.
    PortName,
}

/// The copy itself, with what becomes of an address.
pub(crate) fn copy(
    doc: &Document,
    options: RedactOptions,
    ids: &mut Ids,
    real: &Real,
    mut address: impl FnMut(&Option<String>, In) -> Option<String>,
) -> Redacted {
    let mut groups = Ids::default();
    let mut names = Names { last: HashMap::new(), real };
    let title = "Network design";
    let mut out = Document::new(if real.texts.contains(&word(title)) { "Safe copy" } else { title });
    let mut vlan_lists = 0;

    out.layers = doc
        .layers
        .iter()
        .map(|l| Layer {
            id: ids.add(&l.id),
            visible: l.visible,
            locked: l.locked,
            ..Layer::new(names.next("Layer"), l.order)
        })
        .collect();
    if out.layers.is_empty() {
        out.layers.insert(Layer::new(names.next("Layer"), 0.));
    }
    let first_layer = out.layers.at(0).map(|l| l.id.clone()).unwrap_or_default();
    // Everything that can be pointed at, before anything that points.
    doc.racks.ids().chain(doc.locations.ids()).for_each(|id| drop(ids.add(id)));
    for d in doc.devices.iter() {
        ids.add(&d.id);
        d.interfaces.iter().for_each(|p| drop(ids.add(&p.id)));
    }
    let layer = |ids: &Ids, id: &Id| ids.get(id).unwrap_or_else(|| first_layer.clone());

    for l in doc.locations.iter() {
        let (kind, word) = match &l.kind {
            LocationKind::Site => (LocationKind::Site, "Site"),
            LocationKind::Building => (LocationKind::Building, "Building"),
            LocationKind::Floor => (LocationKind::Floor, "Floor"),
            LocationKind::Row => (LocationKind::Row, "Row"),
            LocationKind::Room | LocationKind::Other(_) => (LocationKind::Room, "Room"),
        };
        out.locations.insert(Location {
            id: ids.add(&l.id),
            parent_id: ids.opt(&l.parent_id),
            color: keep(&l.color, is_colour),
            ..Location::new(names.next(word), kind)
        });
    }
    for r in doc.racks.iter() {
        out.racks.insert(Rack {
            id: ids.add(&r.id),
            location_id: ids.opt(&r.location_id),
            post_type: r.post_type.clone().filter(|v| PostType::ALL.contains(v)),
            width_in: r.width_in,
            max_watts: r.max_watts,
            max_weight_kg: r.max_weight_kg,
            depth_mm: r.depth_mm,
            floor_mm: r.floor_mm,
            order: r.order,
            hide_faceplate_text: r.hide_faceplate_text,
            ..Rack::new(names.next("Rack"), r.ru_height)
        });
    }

    let mut new_names = HashMap::new();
    let mut unknown: BTreeMap<String, Unknown> = BTreeMap::new();
    for d in doc.devices.iter() {
        let device_type = known(&d.device_type, DeviceType::ALL).unwrap_or(DeviceType::Generic);
        // A power strip is no UPS, whatever the file keeps it as.
        let look = d.drawn_look().and_then(|key| device_type.look(key)).filter(|l| l.is_no_ups());
        let name = names.next(look.map_or(type_label(&device_type), |l| l.label));
        new_names.insert(d.id.clone(), name.clone());
        // Parts are named within their device only.
        let parts: HashMap<&Id, Id> = d.parts.iter().map(|p| (&p.id, Id::new())).collect();
        let part = |id: &Option<Id>| id.as_ref().and_then(|id| parts.get(id).cloned());
        let interfaces = d
            .interfaces
            .iter()
            .enumerate()
            .map(|(i, p)| Interface {
                id: ids.add(&p.id),
                name: port_name(&p.name, |t| address(t, In::PortName))
                    .unwrap_or_else(|| format!("port {}", i + 1)),
                kind: keep(&p.kind, is_medium),
                speed: keep(&p.speed, is_speed),
                vlan: p.vlan.filter(|v| is_vlan((*v).into())),
                side: p.side.as_ref().and_then(|v| known(v, Face::ALL)),
                through_to: ids.opt(&p.through_to),
                ip: address(&p.ip, In::Field),
                notes: None,
                // Only one of our own, and never somebody's words.
                module: p.module.as_deref().and_then(Module::find).map(|m| m.key.to_owned()),
                part_id: part(&p.part_id),
                tagged_vlans: p.tagged_vlans.iter().copied().filter(|v| is_vlan((*v).into())).collect(),
                other: Other::new(),
            })
            .collect();
        let mut hardware = |text: &Option<String>, instead: Option<&str>| {
            let text = text.as_deref().filter(|_| options.keep_hardware)?.trim();
            let own = word(text);
            if own.is_empty() || options.known.contains(&own) {
                return (!own.is_empty()).then(|| text.to_owned());
            }
            let stays = options.chosen.contains(&own);
            unknown.entry(own).or_insert_with(|| Unknown { text: text.to_owned(), tells: real.tells(text) });
            if stays { Some(text.to_owned()) } else { instead.map(str::to_owned) }
        };
        let (vendor, model) = (hardware(&d.vendor, Some("a maker")), hardware(&d.model, Some("a model")));
        let inside = d.hardware.iter().filter(|_| options.keep_hardware).filter_map(|h| {
            let kind = known(&h.kind, HardwareKind::ALL)?;
            let size = h.size.as_deref().filter(|size| is_size(size));
            Some(Hardware {
                count: h.count,
                size: size.map(str::to_owned).or_else(|| hardware(&h.size, None)),
                ..Hardware::new(
                    kind.clone(),
                    hardware(&Some(h.name.clone()), Some(built_in(&kind))).unwrap_or_default(),
                )
            })
        });
        let hardware = inside.collect();
        out.devices.insert(Device {
            id: ids.add(&d.id),
            name,
            // One of our own words, so it says nothing about anybody.
            look: d.look.as_deref().and_then(|look| device_type.look(look)).map(|look| look.key.to_owned()),
            width: d.width,
            height: d.height,
            vendor,
            model,
            location_id: ids.opt(&d.location_id),
            management_ip: address(&d.management_ip, In::Field),
            icon_scale: d.icon_scale,
            label_height: d.label_height,
            rack_id: ids.opt(&d.rack_id),
            ru: d.ru,
            ru_span: d.ru_span,
            mount: d.mount.as_ref().and_then(|v| known(v, Mount::ALL)),
            side: d.side.as_ref().and_then(|v| known(v, Face::ALL)),
            bay: d.bay.as_ref().and_then(|v| known(v, Bay::ALL)),
            watts: d.watts,
            weight_kg: d.weight_kg,
            depth_mm: d.depth_mm,
            rack_accessory: d.rack_accessory.as_ref().and_then(|v| known(v, RackAccessory::ALL)),
            topology_role: d.topology_role.as_ref().and_then(|v| known(v, TopologyRole::ALL)),
            airflow: d.airflow.as_ref().and_then(|v| known(v, Airflow::ALL)),
            power_feed: d.power_feed.as_ref().and_then(|v| known(v, PowerFeed::ALL)),
            rated_amps: d.rated_amps,
            rated_volts: d.rated_volts,
            rated_phases: d.rated_phases,
            rated_watts: d.rated_watts,
            battery_wh: d.battery_wh,
            status: d.status.as_ref().and_then(|v| known(v, Lifecycle::ALL)),
            z: d.z,
            group_id: d.group_id.as_ref().map(|g| groups.add(g)),
            parts: d
                .parts
                .iter()
                .filter_map(|p| {
                    Some(DevicePart {
                        id: parts.get(&p.id)?.clone(),
                        side: p.side.as_ref().and_then(|v| known(v, Face::ALL)),
                        x: p.x,
                        y: p.y,
                        rows: p.rows,
                        watts: p.watts,
                        feed: p.feed.as_ref().and_then(|v| known(v, PowerFeed::ALL)),
                        empty: p.empty,
                        hot_swap: p.hot_swap,
                        ..DevicePart::new(known(&p.kind, PartKind::ALL)?)
                    })
                })
                .collect(),
            redundancy: d.redundancy.as_ref().and_then(|v| known(v, Redundancy::ALL)),
            hardware,
            interfaces,
            ..Device::new(device_type, d.x, d.y, layer(ids, &d.layer_id))
        });
    }

    for l in doc.links.iter() {
        let (Some(source), Some(target)) = (ids.get(&l.source_id), ids.get(&l.target_id)) else { continue };
        let mut vlans = |list: &Option<String>| {
            let kept = keep(list, is_vlan_list);
            vlan_lists +=
                usize::from(kept.is_none() && list.as_deref().is_some_and(|l| !l.trim().is_empty()));
            kept
        };
        let mut port = |label: &Option<String>| {
            let label = label.as_deref().filter(|l| !l.trim().is_empty())?;
            Some(port_name(label, |t| address(t, In::PortName)).unwrap_or_else(|| "port".into()))
        };
        out.links.insert(Link {
            id: ids.add(&l.id),
            source_iface_id: ids.opt(&l.source_iface_id),
            target_iface_id: ids.opt(&l.target_iface_id),
            source_interface: port(&l.source_interface),
            target_interface: port(&l.target_interface),
            link_type: keep(&l.link_type, is_medium),
            bandwidth: keep(&l.bandwidth, is_speed),
            mode: l.mode.as_ref().and_then(|v| known(v, LinkMode::ALL)),
            inferred: l.inferred,
            waypoints: l.waypoints.clone(),
            arrow: l.arrow.as_ref().and_then(|v| known(v, Arrow::ALL)),
            style: l.style.as_ref().and_then(|v| known(v, LineStyle::ALL)),
            color: keep(&l.color, is_colour),
            width: l.width,
            routing: l.routing.as_ref().and_then(|v| known(v, Routing::ALL)),
            split_vlans: l.split_vlans,
            label_at: l.label_at,
            vlan: vlans(&l.vlan),
            native_vlan: vlans(&l.native_vlan),
            lacp: keep(&l.lacp, is_channel),
            poe: l.poe,
            speed_down: keep(&l.speed_down, is_speed),
            speed_up: keep(&l.speed_up, is_speed),
            as_is: l.as_is,
            ..Link::new(source, target, layer(ids, &l.layer_id))
        });
    }

    for v in doc.vlans.iter().filter(|v| is_vlan(v.vlan_id)) {
        out.vlans.insert(Vlan { color: keep(&v.color, is_colour), ..Vlan::new(v.vlan_id, "") });
    }
    for s in doc.subnets.iter() {
        // Text that is not a range could say anything.
        if let Some(cidr) = address(&Some(s.cidr.clone()), In::Field) {
            let gateway = address(&s.gateway, In::Field);
            out.subnets.insert(Subnet {
                gateway,
                vlan_id: s.vlan_id.filter(|v| is_vlan(*v)),
                ..Subnet::new(cidr)
            });
        }
    }
    for c in doc.rack_cables.iter() {
        let end = |e: &PortRef| {
            Some(PortRef { device_id: ids.get(&e.device_id)?, iface_id: ids.get(&e.iface_id)? })
        };
        if let (Some(a), Some(b)) = (end(&c.a_end), end(&c.b_end)) {
            let colour = Some(c.color.trim()).filter(|c| is_colour(c)).unwrap_or("#64748b");
            out.rack_cables.insert(RackCable {
                length_ft: c.length_ft,
                estimated_ft: c.estimated_ft,
                given_ft: c.given_ft,
                kind: c.kind.as_ref().and_then(|v| known(v, CableKind::ALL)),
                as_is: c.as_is,
                ..RackCable::new(a, b, colour)
            });
        }
    }
    for v in doc.views.iter() {
        out.views.insert(View {
            hidden_layers: v.hidden_layers.iter().filter_map(|id| ids.get(id)).collect(),
            projection: v.projection.as_ref().and_then(|p| known(p, Projection::ALL)),
            ..View::new(names.next("View"))
        });
    }

    let runs = doc.tally();
    let mut dropped = Dropped {
        notes: written_notes(doc),
        rules: doc.invariants.len() + doc.custom_rules.len(),
        services: runs.services,
        hosts: runs.hosts,
        people: doc.people.len(),
        purchases: doc.purchases.len(),
        vlan_lists,
        ..Dropped::default()
    };
    if options.keep_floor_plans {
        dropped.floor_pictures = floor_plans(doc, &mut out, ids, options.keep_floor_pictures);
    } else {
        dropped.floor_plans = doc.floor_plans.len();
    }
    for o in doc.objects.iter() {
        match &o.content {
            ObjectContent::Text { .. } => dropped.notes += 1,
            ObjectContent::Image { .. } => dropped.pictures += 1,
            ObjectContent::Unknown { .. } => dropped.unknown += 1,
            ObjectContent::Shape { shape, label, fill, stroke } => {
                let shape = known(shape, ShapeKind::ALL).unwrap_or(ShapeKind::Rect);
                let mut zone = CanvasObject::shape(o.bounds(), shape.clone(), layer(ids, &o.layer_id));
                zone.z = o.z;
                zone.group_id = o.group_id.as_ref().map(|g| groups.add(g));
                let named = label.as_deref().is_some_and(|l| !l.trim().is_empty());
                zone.content = ObjectContent::Shape {
                    shape,
                    label: named.then(|| names.next("Zone")),
                    fill: keep(fill, is_colour),
                    stroke: keep(stroke, is_colour),
                };
                out.objects.insert(zone);
            }
        }
    }
    Redacted { document: out, names: new_names, dropped, unknown: unknown.into_values().collect() }
}

/// How many things have notes in their details. What runs here is counted as a whole.
fn written_notes(doc: &Document) -> usize {
    let devices = doc.devices.iter().flat_map(|d| {
        d.interfaces.iter().map(|p| &p.notes).chain(d.hardware.iter().map(|h| &h.notes)).chain([&d.notes])
    });
    let rest = doc.vlans.iter().map(|v| &v.notes).chain(doc.subnets.iter().map(|s| &s.notes));
    let rest = rest.chain(doc.rack_cables.iter().map(|c| &c.notes));
    let places = doc.racks.iter().map(|r| &r.notes).chain(doc.locations.iter().map(|l| &l.notes));
    let written = |text: &&Option<String>| text.as_deref().is_some_and(|t| !t.trim().is_empty());
    devices.chain(rest).chain(places).filter(written).count()
}

/// Copies the plans of floors: only what is measured, and what stands on them. Returns how many
/// lost their picture.
fn floor_plans(doc: &Document, out: &mut Document, ids: &mut Ids, pictures: bool) -> usize {
    let mut lost = 0;
    for p in doc.floor_plans.iter() {
        let own = p.picture.as_ref().and_then(|lies| Some((lies, doc.picture_or_drawing(&lies.picture_id)?)));
        let own = own.filter(|(_, own)| pictures && !p.hides_some((own.width.into(), own.height.into())));
        lost += usize::from(p.picture.is_some() && own.is_none());
        let picture = own.map(|(lies, picture)| {
            out.add_picture(&picture);
            PlanPicture {
                x: lies.x,
                y: lies.y,
                scale: lies.scale,
                turn: lies.turn,
                strength: lies.strength,
                unsure: lies.unsure,
                ..PlanPicture::new(picture.id)
            }
        });
        out.floor_plans.insert(FloorPlan {
            id: ids.add(&p.id),
            metres_per_unit: p.metres_per_unit,
            north: p.north,
            order: p.order,
            picture,
            ..FloorPlan::new(ids.opt(&p.location_id), p.width, p.height)
        });
    }
    for o in doc.room_outlines.iter() {
        if let Some(plan) = ids.get(&o.floor_plan_id) {
            out.room_outlines.insert(RoomOutline::new(plan, ids.opt(&o.location_id), o.corners.clone()));
        }
    }
    for s in doc.spots.iter().filter(|s| doc.has_thing(&s.what)) {
        if let (Some(plan), Some(thing)) = (ids.get(&s.floor_plan_id), ids.get(&s.what.id)) {
            let what = SpotThing::new(s.what.kind.clone(), thing);
            out.spots.insert(Spot { turn: s.turn, ..Spot::new(plan, what, s.at()) });
        }
    }
    lost
}

/// A word from a fixed set. One this version does not know could be anything.
fn known<T: Clone + PartialEq>(value: &T, all: &[T]) -> Option<T> {
    all.contains(value).then(|| value.clone())
}

fn keep(text: &Option<String>, allowed: fn(&str) -> bool) -> Option<String> {
    let text = text.as_deref()?.trim();
    allowed(text).then(|| text.to_owned())
}

fn is_colour(text: &str) -> bool {
    text.strip_prefix('#')
        .is_some_and(|hex| matches!(hex.len(), 3 | 4 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn built_in(kind: &HardwareKind) -> &'static str {
    match kind {
        HardwareKind::Processor => "a processor",
        HardwareKind::Memory => "memory",
        HardwareKind::Disk => "a disk",
        HardwareKind::Graphics => "a graphics card",
        HardwareKind::Network => "a network card",
        HardwareKind::Board => "a board",
        HardwareKind::Other(_) => "a part",
    }
}

/// How much something holds or how fast it is, such as "8 TB" or "2x 480 GB", and nothing else.
fn is_size(text: &str) -> bool {
    let text = text.to_lowercase().replace(' ', "");
    let amount = |n: &str| {
        let (whole, part) = n.split_once('.').unwrap_or((n, "0"));
        is_digits(whole, 5) && is_digits(part, 2)
    };
    let unit = text.trim_start_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | 'x'));
    let numbers = &text[..text.len() - unit.len()];
    let units = "kb mb gb tb pb kib mib gib tib pib k m g t gbe gbps gbit/s mhz ghz w cores threads";
    numbers.split('x').count() < 3 && numbers.split('x').all(amount) && units.split(' ').any(|u| u == unit)
}

fn is_vlan(number: i64) -> bool {
    (1..=4094).contains(&number)
}

/// Numbers of VLANs and nothing else, such as "10, 20-29". A telephone number is not one.
fn is_vlan_list(text: &str) -> bool {
    let number = |n: &str| is_digits(n, 4) && !n.starts_with('0') && n.parse().is_ok_and(is_vlan);
    let entry = |entry: &str| match entry.split_once('-') {
        Some((from, to)) => number(from.trim()) && number(to.trim()),
        None => number(entry.trim()),
    };
    text.len() <= 200 && text.split([',', ';']).all(entry)
}

fn is_digits(text: &str, most: usize) -> bool {
    (1..=most).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
}

/// A port-channel, such as "Po1" or "lag 3".
fn is_channel(text: &str) -> bool {
    let text = text.to_lowercase();
    let text = ["port-channel", "eth-trunk", "bond", "lag", "po", "ae"]
        .iter()
        .find_map(|word| text.strip_prefix(word))
        .unwrap_or(&text);
    is_digits(text.trim_start().trim_start_matches('-'), 4)
}

/// What a link is made of.
fn is_medium(text: &str) -> bool {
    const MEDIA: &str = " ethernet copper fiber fibre wifi wi-fi wireless dac aoc rj45 rj-45 cat5 cat5e cat6 \
        cat6a cat7 cat8 sfp sfp+ sfp28 qsfp qsfp+ qsfp28 qsfp-dd lc sc om1 om2 om3 om4 om5 os1 os2 smf mmf \
        serial vpn tunnel power console usb coax dsl lte 5g satellite c5 c6 c7 c8 c13 c14 c15 c16 c19 c20 \
        schuko nema ";
    if CONNECTORS.iter().any(|(_, words)| words.contains(&text)) {
        return true;
    }
    let text = text.to_lowercase();
    let text = text.strip_prefix("iec ").unwrap_or(&text);
    !text.contains(char::is_whitespace) && MEDIA.contains(&format!(" {text} ")) && !text.is_empty()
}

/// A speed such as "10G", "2.5 Gbps", "1000BASE-T" or "4x25G".
fn is_speed(text: &str) -> bool {
    let text = text.to_lowercase().replace(' ', "");
    let digits = |t: &str| t.len() - t.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let mut rest = text.as_str();
    let count = digits(rest);
    if count == 0 || count > 5 {
        return false;
    }
    rest = &rest[count..];
    for (mark, most) in [('.', 2), ('x', 3)] {
        if let Some(after) = rest.strip_prefix(mark) {
            let count = digits(after);
            if count == 0 || count > most {
                return false;
            }
            rest = &after[count..];
        }
    }
    // The unit and form are a fixed set, so nothing can be spelt out in them.
    let rest = rest.strip_prefix(['k', 'm', 'g', 't']).unwrap_or(if count >= 2 { rest } else { "?" });
    matches!(rest, "" | "b" | "bps" | "b/s" | "bit/s" | "be" | "e")
        || rest.strip_prefix("base-").is_some_and(|form| {
            matches!(
                form.trim_end_matches(|c: char| c.is_ascii_digit()),
                "t" | "tx"
                    | "sx"
                    | "lx"
                    | "zx"
                    | "sr"
                    | "lr"
                    | "er"
                    | "zr"
                    | "cr"
                    | "kr"
                    | "cx"
                    | "dr"
                    | "fr"
            )
        })
}

/// A port name that describes hardware ("Gi1/0/24"), not a place or a customer. An address in its
/// place, also after a word as in "lan 10.0.0.1", becomes what it is elsewhere in the copy.
fn port_name(text: &str, address: impl FnOnce(&Option<String>) -> Option<String>) -> Option<String> {
    // Longest first where one starts another.
    const WORDS: &str = "twentyfivegige tengigabitethernet fortygigabitethernet gigabitethernet fastethernet \
        hundredgige port-channel management loopback ethernet sfpplus tengige console bridge outlet combo ether \
        front qsfp sfp+ mgmt vlan rear port bond psu usb aux con lan wan sfp enp eno ens fifo twe eth ge gi te \
        xe fo hu et en em fa fe ma lo po ae in out p f r";
    let name = text.trim();
    let lower = name.to_ascii_lowercase();
    fn number(rest: &str) -> &str {
        rest.strip_prefix([' ', '-', '_']).unwrap_or(rest)
    }
    // What may be a number: all of it, or what comes after a word.
    let numbers = || {
        let after = WORDS.split_whitespace().filter_map(|word| lower.strip_prefix(word));
        [lower.as_str()].into_iter().chain(after).map(number)
    };
    let is_address = |t: &&str| parse_ip(t).is_some() || parse_ip_with_prefix(t).is_some();
    if let Some(own) = numbers().find(is_address) {
        let word = &name[..name.len() - own.len()];
        return address(&Some(own.to_owned())).map(|new| format!("{word}{new}"));
    }
    // Slots and ports are short. More dots or colons than one make part of an address.
    let slots = |n: &str| {
        let seldom = ['.', ':', 's', 'f'].iter().all(|mark| n.matches(*mark).count() < 2);
        let parts: Vec<&str> = n.split('/').collect();
        let (last, before) = parts.split_last().unwrap_or((&"", &[]));
        seldom
            && before.len() < 4
            && before.iter().all(|n| is_digits(n, 3))
            && last.split(['.', ':', 's', 'f']).all(|n| is_digits(n, 4))
    };
    // `C13-2` on a strip, and `C13` in a panel of ports from A1 to D24.
    let spot = || {
        let (at, number) = lower.split_once(['-', ' ']).unwrap_or((&lower, "1"));
        at.strip_prefix(|c: char| c.is_ascii_lowercase()).is_some_and(|n| is_digits(n, 2))
            && is_digits(number, 3)
    };
    let fits = numbers().any(|n| n.is_empty() || slots(n)) || spot();
    (fits && !name.is_empty()).then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use nexmap_engine::ip::parse_host;
    use serde_json::{Value, json};

    use super::*;
    use crate::testing::*;

    const MARK: &str = "ACME";

    fn private(text: &str) -> String {
        format!("{MARK} {text}")
    }

    /// "~" stands for the mark.
    const SECRET: &str = r##"{
    "schemaVersion": 8, "appVersion": "1",
    "project": { "id": "~p", "name": "~HQ", "createdAt": "~then", "updatedAt": "~now",
        "description": "~d", "units": "~u", "labelScheme": "~{panel}-{port}" },
    "layers": [{ "id": "~layer", "name": "~layer", "visible": true, "locked": false, "order": 0 }],
    "devices": [
        { "id": "~d1", "kind": "device", "type": "firewall", "name": "~fw", "x": 0, "y": 0,
            "width": 56, "height": 40, "layerId": "~layer", "vendor": "~vendor", "model": "~model",
            "role": "~role", "location": "~loc", "locationId": "~site",
            "managementIp": "10.20.30.1", "notes": "~n", "descriptionHtml": "~<b>",
            "fill": "~f", "rackId": "~rack", "ru": 3, "mount": "~m", "side": "~s", "bay": "~b",
            "rackAccessory": "~ra", "topologyRole": "~tr", "airflow": "~a", "powerFeed": "~pf",
            "status": "~st", "serial": "~sn", "assetTag": "~at", "owner": "~o",
            "warrantyExpiry": "~2031", "groupId": "~g", "hostname": "~h", "system": "~s",
            "hardware": [{ "id": "~hw", "kind": "~cpu", "name": "~cpu", "size": "~s", "notes": "~n" }],
            "pools": [{ "id": "~pool", "name": "~pool", "layout": "~l", "size": "~s", "notes": "~n" }],
            "wifi": [{ "id": "~w", "name": "~wifi", "vlan": 10, "notes": "~n" }],
            "interfaces": [
                { "id": "~if1", "name": "Gi0/1", "kind": "~k", "speed": "~10G", "vlan": 10,
                    "side": "~s", "throughTo": "~if2", "ip": "10.20.30.4/24", "notes": "~n" },
                { "id": "~if2", "name": "~uplink to bank" }
            ] },
        { "id": "~d2", "kind": "device", "type": "~type", "name": "~sw", "x": 0, "y": 0,
            "width": 56, "height": 40, "layerId": "~layer", "managementIp": "~not an address",
            "interfaces": [{ "id": "~if3", "name": "Gi0/1" }] }
    ],
    "links": [{ "id": "~l", "kind": "link", "name": "~l", "sourceId": "~d1", "targetId": "~d2",
        "sourceIfaceId": "~if1", "targetIfaceId": "~if3", "sourceInterface": "~p",
        "targetInterface": "~p", "linkType": "~t", "bandwidth": "10G", "mode": "~m",
        "layerId": "~layer", "arrow": "~a", "style": "~s", "color": "~c", "routing": "~r",
        "vlan": "~10,20", "nativeVlan": "~1", "lacp": "~po", "circuitId": "~c", "poe": true,
        "speedDown": "~1G", "speedUp": "~1G" }],
    "objects": [
        { "id": "~n", "kind": "text", "x": 0, "y": 0, "width": 9, "height": 9, "layerId": "~layer",
            "blocks": [{ "kind": "paragraph", "spans": [{ "text": "~note" }] }] },
        { "id": "~z", "kind": "shape", "shape": "~s", "x": 0, "y": 0, "width": 9, "height": 9,
            "layerId": "~layer", "label": "~zone", "fill": "~f", "stroke": "~s",
            "groupId": "~g" },
        { "id": "~u", "kind": "~hologram", "x": 0, "y": 0, "width": 9, "height": 9,
            "layerId": "~layer", "beam": "~future" },
        { "id": "~i", "kind": "image", "x": 0, "y": 0, "width": 9, "height": 9,
            "layerId": "~layer", "href": "~data:image/png;base64," }
    ],
    "vlans": [{ "id": "~v", "vlanId": 10, "name": "~v", "color": "~c", "zone": "~z",
        "notes": "~n", "mayReach": [{ "id": "~m", "kind": "~vlan", "toId": "~v", "only": "~o" }] }],
    "subnets": [
        { "id": "~s", "cidr": "10.20.30.0/24", "name": "~s", "gateway": "10.20.30.1", "vlanId": 10,
            "zone": "~z", "notes": "~n" },
        { "id": "~s2", "cidr": "~range" }
    ],
    "racks": [{ "id": "~rack", "name": "~rack", "ruHeight": 42, "site": "~s",
        "locationId": "~site", "notes": "~n", "postType": "~p", "presetId": "~p" }],
    "rackCables": [{ "id": "~c", "aEnd": { "deviceId": "~d1", "ifaceId": "~if1" },
        "bEnd": { "deviceId": "~d2", "ifaceId": "~if3" }, "color": "~c", "label": "~l",
        "notes": "~n", "status": "~s", "kind": "~k" }],
    "services": [{ "id": "~srv", "name": "~srv", "kind": "~k", "priority": "~P1", "startOrder": "~first",
        "runsOnNamed": "~old server", "start": "~s", "notes": "~n",
        "needs": [{ "id": "~need", "named": "~search DB", "notes": "~n" }] }],
    "people": [{ "id": "~who", "name": "~who", "kind": "~k",
        "needs": [{ "id": "~need", "named": "~mail" }] }],
    "purchases": [{ "id": "~buy", "kind": "~k", "vendor": "~v", "model": "~m", "color": "~c", "lengthFt": 3,
        "have": 4, "spare": 1, "note": "~n", "own": true, "quantity": 5, "name": "~cage nuts" }],
    "locations": [{ "id": "~site", "name": "~place", "kind": "site", "parentId": "~gone",
        "code": "~c", "notes": "~n" }],
    "views": [{ "id": "~v", "name": "~v", "hiddenLayers": ["~layer", "~gone"],
        "projection": "~p" }],
    "invariants": ["~rule"],
    "customRules": [{ "id": "~r", "kind": "~k", "fromRole": "~f", "toRole": "~t", "min": 1,
        "subnet": "~s", "pattern": "~p" }],
    "enforcedRules": ["~rule"],
    "interfaces": ["~i"], "assets": ["~a"], "customFields": ["~c"]
}"##;

    /// A design with something private in every field that takes text, including
    /// fields and words this version does not know.
    fn secret() -> Document {
        let extra = json!({ "somethingNew": private("future") });
        let mut value: Value = serde_json::from_str(&SECRET.replace('~', &private(""))).unwrap();
        // An unknown field on everything.
        fn sprinkle(value: &mut Value, extra: &Value) {
            match value {
                Value::Array(items) => items.iter_mut().for_each(|v| sprinkle(v, extra)),
                Value::Object(map) => {
                    map.values_mut().for_each(|v| sprinkle(v, extra));
                    if map.contains_key("id") {
                        map.extend(extra.as_object().unwrap().clone());
                    }
                }
                _ => {}
            }
        }
        sprinkle(&mut value, &extra);
        serde_json::from_value(value).unwrap()
    }

    fn strings(value: &Value, path: &str, out: &mut Vec<(String, String)>) {
        match value {
            Value::String(s) => out.push((path.to_owned(), s.clone())),
            Value::Array(items) => items.iter().for_each(|v| strings(v, path, out)),
            Value::Object(map) => map.iter().for_each(|(k, v)| strings(v, &format!("{path}.{k}"), out)),
            _ => {}
        }
    }

    #[test]
    fn nothing_private_survives_wherever_it_was() {
        let redacted = redact(&secret(), RedactOptions::default());
        let value = serde_json::to_value(&redacted.document).unwrap();
        // New ids are random, and the time at which the copy was made has any numbers.
        let mut found = Vec::new();
        strings(&value, "", &mut found);
        let new = found.iter().filter(|(path, own)| {
            let is_time = |c: char| c.is_ascii_digit() || "-:.TZ".contains(c);
            let id = [".id", "Id", ".hiddenLayers"].iter().any(|end| path.ends_with(end))
                && own.len() == Id::new().as_str().len();
            id || path.starts_with(".project.")
                && path.ends_with("At")
                && own.len() > 19
                && own.chars().all(is_time)
        });
        let text = new.fold(value.to_string(), |text, (_, own)| text.replace(own.as_str(), ""));
        for word in [MARK, "10.20.30", "2031", "somethingNew"] {
            assert!(!text.contains(word), "{word} in {text}");
        }
    }

    #[test]
    fn every_text_field_of_the_test_design_is_marked() {
        // Guards the test above: a field added to the format must be added to `secret`.
        let mut found = Vec::new();
        strings(&serde_json::to_value(secret()).unwrap(), "", &mut found);
        let plain = ["device", "firewall", "link", "text", "shape", "image", "paragraph", "site"];
        for (path, value) in found {
            let about_the_app = [".appVersion", ".madeWith"].contains(&path.as_str());
            let data = value.starts_with("10") || value == "Gi0/1" || about_the_app;
            assert!(value.contains(MARK) || plain.contains(&value.as_str()) || data, "{path} = {value}");
        }
    }

    #[test]
    fn the_shape_of_the_design_stays() {
        let r = redact(&secret(), RedactOptions::default());
        let doc = &r.document;
        let [fw, other] = [0, 1].map(|i| doc.devices.at(i).unwrap());
        assert_eq!((fw.name.as_str(), other.name.as_str()), ("Firewall 1", "Node 1"));
        assert_eq!(r.names[&Id::from(private("d1"))], "Firewall 1");
        let ports: Vec<&str> = fw.interfaces.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(ports, ["Gi0/1", "port 2"]);
        let link = doc.links.at(0).unwrap();
        assert_eq!((&link.source_id, &link.target_id), (&fw.id, &other.id));
        assert_eq!(link.source_iface_id.as_ref(), Some(&fw.interfaces[0].id));
        assert_eq!((link.bandwidth.as_deref(), &link.vlan), (Some("10G"), &None));
        assert_eq!(fw.rack_id.as_ref(), Some(&doc.racks.at(0).unwrap().id));
        assert_eq!(fw.group_id, doc.objects.at(0).unwrap().group_id);
        assert_eq!((doc.rack_cables.len(), doc.objects.len(), doc.subnets.len()), (1, 1, 1));
        assert_eq!(
            r.dropped,
            Dropped {
                notes: 9,
                pictures: 1,
                unknown: 1,
                rules: 2,
                vlan_lists: 2,
                services: 1,
                people: 1,
                purchases: 1,
                ..Dropped::default()
            }
        );

        let subnet = doc.subnets.at(0).unwrap();
        assert_eq!(subnet.gateway, fw.management_ip, "the gateway is still the firewall");
        let range = Cidr::parse(&subnet.cidr).unwrap();
        assert!(range.contains(parse_host(fw.interfaces[0].ip.as_deref().unwrap()).unwrap()));
    }

    #[test]
    fn plans_of_floors_stay_only_when_asked_for_and_their_pictures_only_then() {
        let mut doc = secret();
        let picture = Picture {
            id: "sha256-plan".into(),
            href: "data:image/png;base64,QUNNRQ==".into(),
            width: 90,
            height: 50,
        };
        doc.add_picture(&picture);
        let (device, rack) = (doc.devices.at(0).unwrap().id.clone(), doc.racks.at(0).unwrap().id.clone());
        let place = doc.locations.at(0).unwrap().id.clone();
        let marked = Other::from_iter([("label".to_owned(), json!(private("words")))]);
        let mut plan = FloorPlan::new(Some(place.clone()), 90., 50.);
        (plan.id, plan.metres_per_unit, plan.other) = (private("plan").into(), Some(0.1), marked.clone());
        plan.picture = Some(PlanPicture { other: marked.clone(), ..PlanPicture::new(picture.id.clone()) });
        let corners = [(0., 0.), (9., 0.), (9., 9.)].map(|(x, y)| Point { x, y });
        let mut outline = RoomOutline::new(plan.id.clone(), Some(place), corners.into());
        (outline.id, outline.other) = (private("outline").into(), marked.clone());
        for (n, what) in [
            SpotThing::device(device),
            SpotThing::rack(rack),
            SpotThing::new("later".into(), private("x").into()),
        ]
        .into_iter()
        .enumerate()
        {
            let spot = Spot::new(plan.id.clone(), what, Point { x: n as f64, y: 4. });
            doc.spots.insert(Spot { id: private(&n.to_string()).into(), other: marked.clone(), ..spot });
        }
        doc.floor_plans.insert(plan);
        doc.room_outlines.insert(outline);

        let made = |keep_floor_plans, keep_floor_pictures| {
            let r =
                redact(&doc, RedactOptions { keep_floor_plans, keep_floor_pictures, ..Default::default() });
            let mut found = Vec::new();
            strings(&serde_json::to_value(&r.document).unwrap(), "", &mut found);
            let told: Vec<_> = found.iter().filter(|(_, text)| text.contains(MARK)).collect();
            assert!(told.is_empty(), "{told:?}");
            r
        };
        let plain = made(false, true);
        assert!(plain.document.floor_plans.is_empty() && plain.document.spots.is_empty());
        assert!(plain.document.assets.is_empty() && plain.document.room_outlines.is_empty());
        assert_eq!((plain.dropped.floor_plans, plain.dropped.floor_pictures), (1, 0));

        let plans = made(true, false);
        let copy = &plans.document;
        assert_eq!((plans.dropped.floor_plans, plans.dropped.floor_pictures), (0, 1));
        assert_eq!((copy.floor_plans.len(), copy.room_outlines.len(), copy.spots.len()), (1, 1, 2));
        assert!(copy.spots.iter().all(|s| copy.has_thing(&s.what)));
        assert!(copy.floor_plans.at(0).unwrap().picture.is_none() && copy.assets.is_empty());
        assert_eq!(
            copy.outline_at(copy.floor_plans.ids().next().unwrap(), Point { x: 5., y: 4. }).unwrap().corners,
            corners
        );

        let all = made(true, true).document;
        let lies = all.floor_plans.at(0).unwrap().picture.clone().unwrap();
        assert_eq!(all.picture(&lies.picture_id), Some(picture));
    }

    /// Anything can be written there, so only what everybody knows stays by itself.
    #[test]
    fn words_about_gear_stay_only_if_they_are_known_or_chosen() {
        let mut doc = Document::new("Harbour House");
        let layer = doc.layers.at(0).unwrap().id.clone();
        let part =
            |kind, name: &str, size: &str| Hardware { size: Some(size.into()), ..Hardware::new(kind, name) };
        doc.devices.insert(Device {
            vendor: Some("Synology".into()),
            model: Some("DS920+ (Anna)".into()),
            serial: Some("X4Q-77".into()),
            hardware: vec![
                part(HardwareKind::Disk, "Disk X4Q-77", "8 TB"),
                part(HardwareKind::Memory, "Next to 10.0.0.4", "for Anna"),
            ],
            ..Device::new(DeviceType::Nas, 0., 0., layer)
        });
        let copy = |options: RedactOptions| {
            let made = redact(&doc, options);
            let d = made.document.devices.at(0).unwrap().clone();
            let words: Vec<_> = d.hardware.iter().map(|h| (h.name.clone(), h.size.clone())).collect();
            (d.vendor, d.model, words, made.unknown)
        };
        let some = |text: &str| Some(text.to_owned());
        let known: Arc<HashSet<String>> = Arc::new(["synology".to_owned()].into());
        let on = RedactOptions { keep_hardware: true, known, ..Default::default() };

        let (vendor, model, inside, unknown) = copy(on.clone());
        assert_eq!((vendor, model), (some("Synology"), some("a model")));
        assert_eq!(inside, [("a disk".to_owned(), some("8 TB")), ("memory".to_owned(), None)]);
        let told: Vec<_> = unknown.iter().map(|u| (u.text.as_str(), u.tells)).collect();
        assert_eq!(
            told,
            [
                ("Disk X4Q-77", Some("a serial number")),
                ("DS920+ (Anna)", None),
                ("for Anna", None),
                ("Next to 10.0.0.4", Some("an address")),
            ]
        );
        // Somebody looked at it. It is still in the list, so that it can be taken back.
        let (_, model, _, unknown) =
            copy(RedactOptions { chosen: ["ds920+ (anna)".into()].into(), ..on.clone() });
        assert_eq!((model, unknown.len()), (some("DS920+ (Anna)"), 4));
        let (vendor, model, inside, unknown) = copy(RedactOptions { keep_hardware: false, ..on });
        assert_eq!((vendor, model, inside.len(), unknown.len()), (None, None, 0, 0));
    }

    #[test]
    fn what_words_about_gear_hold_is_told_where_it_can_be() {
        let mut doc = Document::new("Harbour House");
        doc.people.insert(Person::new("Anna Field", PersonKind::Person));
        let layer = doc.layers.at(0).unwrap().id.clone();
        let switch = Device {
            name: "Qxcore".into(),
            hostname: Some("qxhost.example.net".into()),
            asset_tag: Some("INV-77".into()),
            ..Device::new(DeviceType::Switch, 0., 0., layer.clone())
        };
        let line = Link::new(switch.id.clone(), switch.id.clone(), layer);
        doc.links.insert(Link { circuit_id: Some("LINE-88".into()), ..line });
        doc.devices.insert(switch);
        doc.locations.insert(Location::new("Qxnorth Depot", LocationKind::Site));
        let real = Real::of(&doc);
        for (text, what) in [
            ("Qxcore Switch", "the name of a device"),
            ("T7 qxhost", "the name of a device"),
            ("LaserJet Qxnorth Depot", "the name of a place"),
            ("Box INV-77", "an asset tag"),
            ("Router LINE-88", "a circuit number"),
            ("Router (10.1.2.3)", "an address"),
            ("NIC 00-11-22-33-44-55", "an address"),
            ("from it@example.net", "an e-mail address"),
            ("see https://example.net/x", "a web address"),
            ("nas.example.net", "a web address"),
            ("NAS (Anna)", "a name"),
            ("field-nas", "a name"),
            ("harbour house switch", "a name"),
            ("bought 2026-12-24", "a long number"),
            ("0201 555 0123", "a long number"),
        ] {
            assert_eq!(real.tells(text), Some(what), "{text}");
        }
        for text in [
            "Catalyst 9300-48P",
            "DL380 Gen11",
            "CCR2004-16G-2S+",
            "Savannah 3",
            "PowerEdge R750",
            "ST12000NM0127",
        ] {
            assert_eq!(real.tells(text), None, "{text}");
        }
        for size in ["8 TB", "2x 480 GB", "1.92TB", "64 GiB", "3.2 GHz", "10G"] {
            assert!(is_size(size), "{size}");
        }
        for not in ["", "8", "TB", "for Anna", "8 TB Anna", "10.20.30.4", "2x3x4 GB", "123456 GB"] {
            assert!(!is_size(not), "{not}");
        }
    }

    #[test]
    fn membership_holds_for_any_prefix_length() {
        let nets = [
            "10.0.0.0/8",
            "10.1.0.0/16",
            "10.2.128.0/17",
            "10.3.4.0/22",
            "10.3.4.64/26",
            "192.168.0.0/16",
            "192.168.4.0/23",
            "192.168.5.128/25",
            "203.0.0.0/22",
            "203.0.2.0/24",
            "172.16.0.0/12",
            "172.20.0.0/14",
            "0.0.0.0/0",
            "fd00:1:2::/48",
            "fd00:1:2:3::/64",
            "fd00:1:2:3::/80",
            "fd00:1:2:3::/96",
            "fd00:1:2:3::40/122",
            "fd00:1:2:3::1:0/112",
            "fd00:1:2:3::1:80/121",
            "fd00:1:2:3:9::/80",
        ];
        for seed in 0..40 {
            let ranges = nets.iter().filter_map(|n| Cidr::parse(n));
            let (mut map, mut r) = (AddressMapper::new(ranges), Random(seed));
            let mut hosts: HashSet<String> = HashSet::new();
            for _ in 0..12 {
                let [a, b, c] = [0; 3].map(|_| r.below(256));
                hosts.insert(format!("10.{}.{b}.{c}", a % 4));
                hosts.insert(format!("192.168.{}.{c}", b % 8));
                hosts.insert(format!("203.0.{}.{c}", b % 4));
                hosts.insert(format!("172.{}.{b}.{c}", 16 + a % 16));
                hosts.insert(format!("fd00:1:{}:{}::{c:x}", a % 4, b % 4));
                hosts.insert(format!("fd00:1:2:3::{c:x}"));
                hosts.insert(format!("fd00:1:2:3::{:x}:{c:x}", 1 + a % 2));
                hosts.insert(format!("fd00:1:2:3:{:x}::{b:x}:{c:x}", 8 + a % 2));
                hosts.insert(format!("fd00:1:2:3:{a:x}aa:{b:x}ff:fe00:{c:x}"));
            }
            for net in nets {
                let new = Cidr::parse(&map.map(net).unwrap()).unwrap();
                assert!(map.map(net).unwrap().starts_with(&new.network().to_string()), "still a network");
                for host in &hosts {
                    let was = Cidr::parse(net).unwrap().contains(parse_ip(host).unwrap());
                    let is = new.contains(parse_ip(&map.map(host).unwrap()).unwrap());
                    assert_eq!(was, is, "{host} in {net}");
                }
            }
            let mapped: HashSet<_> = hosts.iter().map(|h| map.map(h)).collect();
            assert_eq!(mapped.len(), hosts.len(), "no two become one");
        }
    }

    /// Whatever was the network, its last address or a host of a range is that in the copy as well.
    #[test]
    fn a_host_stays_one_in_the_smallest_range_it_is_in() {
        let ranges =
            ["192.168.7.0/24", "192.168.7.64/26", "192.168.7.96/30", "192.168.7.200/31", "192.168.7.9/32"];
        let ranges = ranges.map(|r| Cidr::parse(r).unwrap());
        for _ in 0..40 {
            let mut map = AddressMapper::new(ranges);
            let mut seen = HashSet::new();
            for host in 0..=255 {
                let new = map.map(&format!("192.168.7.{host}")).unwrap();
                let last: u8 = new.rsplit('.').next().unwrap().parse().unwrap();
                assert!(seen.insert(last));
                let of = |n: u8| -> Vec<(bool, bool)> {
                    let ip = IpAddr::from([192, 168, 7, n]);
                    let in_it =
                        |r: &Cidr| (r.contains(ip), r.prefix() < 31 && (r.network() == ip || r.last() == ip));
                    ranges[..4].iter().map(in_it).collect()
                };
                assert_eq!(of(host), of(last), "{host} {last}");
            }
        }
    }

    #[test]
    fn private_stays_private_and_public_never_becomes_special() {
        let (mut changed, mut number) = (0, 0);
        for _ in 0..200 {
            let mut map = AddressMapper::new([]);
            let inside = map.map("10.20.30.1").unwrap();
            assert!(inside.starts_with("10."));
            changed += usize::from(inside != "10.20.30.1");
            number += usize::from(!inside.ends_with(".1"));
            assert!(![0, 255].contains(&inside.rsplit('.').next().unwrap().parse::<u8>().unwrap()));
            assert!(map.map("192.168.7.1/24").unwrap().starts_with("192.168."));
            let public = map.map("198.51.100.8").unwrap();
            let first: u8 = public.split('.').next().unwrap().parse().unwrap();
            assert!((1..224).contains(&first) && ![10, 100, 127, 169, 172, 192].contains(&first), "{public}");
        }
        assert!(changed > 190 && number > 190, "{changed} {number}");
        let mut map = AddressMapper::new([]);
        for same in ["0.0.0.0/0", "127.0.0.1", "fe80::1", "::1", "224.0.0.5"] {
            assert_eq!(map.map(same).as_deref(), Some(same));
        }
        for not in ["bank-hq", "", "10.0.0.1/99", "10.0.0.1/24/3", "1.2.3"] {
            assert_eq!(map.map(not), None);
        }
    }

    #[test]
    fn hardware_addresses_inside_ipv6_are_replaced() {
        let mut map = AddressMapper::new([]);
        let net = map.map("2a02:1234:5678:9abc::/64").unwrap();
        let host = map.map("2a02:1234:5678:9abc:021a:2bff:fe3c:4d5e").unwrap();
        assert!(net.starts_with("2001:db8:") && !host.contains("2bff:fe3c"));
        assert!(Cidr::parse(&net).unwrap().contains(parse_ip(&host).unwrap()));
        let short = map.map("2a02:1234:5678:9abc::25/64").unwrap();
        assert!(!short.ends_with(":25/64") && !short.ends_with("::/64"), "{short}");
    }

    /// Every ending in a small range is one of that range again, and another one where there is room.
    #[test]
    fn an_ipv6_ending_is_shuffled_within_its_range() {
        for prefix in 113..128 {
            let range = Cidr::parse(&format!("fd00:1:2:3::4:0/{prefix}")).unwrap();
            let mut map = AddressMapper::new([range]);
            let new = Cidr::parse(&map.map(&range.to_string()).unwrap()).unwrap();
            let all = (1u32 << (128 - prefix)).min(300);
            let (mut seen, mut same) = (HashSet::new(), 0);
            for host in 0..all {
                let text = format!("fd00:1:2:3::4:{host:x}");
                let Some(IpAddr::V6(ip)) = map.map(&text).and_then(|t| parse_ip(&t)) else {
                    panic!("{text}")
                };
                assert!(new.contains(ip.into()) && seen.insert(ip), "{ip} in {new}");
                assert_eq!(IpAddr::V6(ip) == new.network(), host == 0);
                same += u32::from(u128::from(ip) as u16 == host as u16);
            }
            assert!(all < 100 || same < 12, "{same} of {all} in a /{prefix}");
        }
    }

    /// People write addresses where the name of a port belongs, and numbers where a VLAN does.
    #[test]
    fn an_address_as_the_name_of_a_port_is_replaced() {
        let ends = |text: &str| {
            let mut doc = secret();
            let id = doc.devices.at(0).unwrap().id.clone();
            doc.devices.update(id.as_str(), |d| {
                d.interfaces[0].name = text.into();
                d.interfaces[1].ip = Some("10.20.30.4/24".into());
            });
            let id = doc.links.at(0).unwrap().id.clone();
            doc.links.update(id.as_str(), |l| {
                (l.source_interface, l.target_interface) = (Some(text.into()), Some(text.into()));
                (l.vlan, l.native_vlan) = (Some("0201 555 0123".into()), Some("5550123".into()));
            });
            let copy = redact(&doc, RedactOptions::default()).document;
            let (device, link) = (copy.devices.at(0).unwrap(), copy.links.at(0).unwrap());
            assert_eq!((&link.vlan, &link.native_vlan), (&None, &None));
            let names = [&link.source_interface, &link.target_interface].map(|n| n.clone().unwrap());
            let own = device.interfaces[1].ip.clone().unwrap();
            ([vec![device.interfaces[0].name.clone()], names.into()].concat(), own)
        };
        // It is the same one as everywhere else, so what belongs together still does.
        for word in ["", "lan ", "WAN-", "Gi"] {
            let (names, own) = ends(&format!("{word}10.20.30.4/24"));
            assert!(names.iter().all(|n| *n == format!("{word}{own}")), "{names:?} {own}");
            let (names, own) = ends(&format!("{word}10.20.30.4"));
            let own = own.strip_suffix("/24").unwrap();
            assert!(names.iter().all(|n| *n == format!("{word}{own}")), "{names:?} {own}");
        }
        for text in ["fd12:3456:789a::1", "lan fd12:3456:789a:1:2:3:4:5/64", "wan 198.51.100.7/29"] {
            let (names, _) = ends(text);
            let word = &text[..text.find(' ').map_or(0, |at| at + 1)];
            let new = |n: &String| {
                n.strip_prefix(word).is_some_and(|n| n != &text[word.len()..] && parse_host(n).is_some())
            };
            assert!(names.iter().all(new), "{names:?}");
        }
        for text in [
            "00:11:22:33:44:55",
            "lan 00:11:22:33:44:55",
            "00-11-22-33-44-55",
            "0011.2233.4455",
            "001122334455",
            "eth0 10.20.30.4",
            "10.20.30.4:443",
            "10.20.30",
            "0201/5550/123",
        ] {
            let (names, _) = ends(text);
            assert_eq!(names, ["port 1", "port", "port"], "{text}");
        }
    }

    #[test]
    fn only_words_about_hardware_are_kept() {
        for name in [
            "Gi1/0/24",
            "Gi1/0/1.100",
            "Te1/1/1",
            "1/0/24",
            "xe-0/0/1:0.4094",
            "enp129s0f1",
            "Vlan1000",
            "ge-0/0/0",
            "ether1",
            "Port-Channel 3",
            "24",
            "enp3s0",
            "eth0.100",
            "WAN",
            "SFP+ 2",
            "C13-24",
            "C19 1",
            "C13",
            "D24",
        ] {
            assert_eq!(port_name(name, Clone::clone).as_deref(), Some(name));
        }
        for name in [
            "uplink to bank",
            "Gi1/0/24 ACME",
            "port-leeds",
            "",
            "p12345",
            "room 4b",
            "c1300",
            "c13-acme",
            "b2-55501",
        ] {
            assert_eq!(port_name(name, Clone::clone), None, "{name}");
        }
        for speed in ["10G", "2.5 Gbps", "1000BASE-T", "10GBASE-SR", "4x25G", "100 Mbit/s", "1 Gb/s"] {
            assert!(is_speed(speed), "{speed}");
        }
        for speed in ["", "fast", "10 for ACME", "10GBASE-ACME", "G", "10acme"] {
            assert!(!is_speed(speed), "{speed}");
        }
        for vlans in ["10", "10, 20-29; 4094"] {
            assert!(is_vlan_list(vlans), "{vlans}");
        }
        for not in ["", "0", "4095", "010", "-", "10-20-30", "555 0123"] {
            assert!(!is_vlan_list(not), "{not}");
        }
        for plug in ["C13", "C14", "c19", "C20", "IEC C14", "Schuko", "C13 outlet"] {
            assert!(is_medium(plug), "{plug}");
        }
        assert!(!is_medium("C13 ACME") && !is_medium("iec acme") && !is_medium("c1"));
        assert!(is_medium("Fibre") && is_medium("cat6a") && !is_medium("lc sc") && !is_medium("leeds"));
        assert!(is_channel("Po1") && is_channel("port-channel 12") && !is_channel("po acme"));
    }

    /// By chance a range could stay as it was, or become another of the design: with only one in
    /// 192.168 that was so in one copy of 256. Those that find no other are left out.
    #[test]
    fn no_range_of_the_design_comes_out_even_where_it_uses_many() {
        let of = |count: usize| {
            let mut d = Document::new("Home");
            for i in 0..count {
                d.subnets.insert(Subnet::new(format!("192.168.{}.0/24", i * 7)));
            }
            d
        };
        let kept = |d: &Document| {
            let copy = redact(d, RedactOptions::default()).document;
            copy.subnets.iter().filter(|s| d.subnets.iter().any(|own| own.cidr == s.cidr)).count()
        };
        let (few, many) = (of(3), of(37));
        assert_eq!((0..2000).map(|_| kept(&few)).sum::<usize>(), 0);
        assert_eq!((0..50).map(|_| kept(&many)).sum::<usize>(), 0);
        // One range for all of it is the same for everybody, and is not drawn for.
        let mut all = Document::new("Home");
        all.subnets.insert(Subnet::new("192.168.0.0/16"));
        assert!(Real::of(&all).ranges.is_empty());
        // An address alone has a range as well, also as the name of a port.
        let mut named = secret();
        let id = named.devices.at(0).unwrap().id.clone();
        named.devices.update(id.as_str(), |x| x.interfaces[0].name = "lan 172.20.9.4".into());
        assert!(Real::of(&named).hosts.contains(&"172.20.9.4".parse().unwrap()));
    }
}
