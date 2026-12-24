//! Subnet calculator: what a range holds, splitting it, and fitting networks of
//! different sizes into one (VLSM).
//!
//! Working out free space uses address intervals, never a loop over addresses, so
//! a /8 with hundreds of subnets in it is no slower than a /24.

use std::net::IpAddr;

use nexmap_engine::ip::{Cidr, InvalidCidr, to_int};
use nexmap_model::{Document, Id, Subnet};
use thiserror::Error;

/// The most subnets one split may produce.
pub const MAX_SPLIT: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum SubnetError {
    #[error(transparent)]
    Invalid(#[from] InvalidCidr),
    #[error("Use a prefix from /{shortest} to /{longest} to split this range.")]
    Prefix { shortest: u8, longest: u8 },
    #[error("That would make more than {MAX_SPLIT} subnets. Choose a shorter prefix.")]
    TooMany,
    #[error("Sizing networks by devices works with IPv4 ranges. For IPv6, use /64 for every network.")]
    NeedsIpv4,
}

/// Everything a subnet calculator shows for a range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubnetInfo {
    /// Normalised: "10.0.0.37/24" becomes 10.0.0.0/24.
    pub cidr: Cidr,
    pub broadcast: Option<IpAddr>,
    /// IPv4 only, like the wildcard mask.
    pub netmask: Option<IpAddr>,
    pub wildcard: Option<IpAddr>,
    pub first_host: IpAddr,
    pub last_host: IpAddr,
    pub usable_hosts: u128,
    /// Stops at the largest number there is for `::/0`.
    pub total_addresses: u128,
}

pub fn calculate(range: &str) -> Result<SubnetInfo, SubnetError> {
    let cidr: Cidr = range.parse()?;
    let hosts = cidr.hosts();
    let netmask = cidr.netmask();
    Ok(SubnetInfo {
        cidr,
        broadcast: cidr.broadcast(),
        netmask: netmask.map(IpAddr::V4),
        wildcard: netmask.map(|m| IpAddr::V4((!u32::from(m)).into())),
        first_host: hosts.first,
        last_host: hosts.last,
        usable_hosts: hosts.count,
        total_addresses: (to_int(cidr.last()) - to_int(cidr.network())).saturating_add(1),
    })
}

/// Cuts a range into equal parts, in address order.
pub fn split(range: &str, prefix: u8) -> Result<Vec<Cidr>, SubnetError> {
    let cidr: Cidr = range.parse()?;
    let space = Space::of(&cidr);
    if prefix < cidr.prefix() || prefix > space.bits {
        return Err(SubnetError::Prefix { shortest: cidr.prefix(), longest: space.bits });
    }
    let count = 1usize
        .checked_shl(u32::from(prefix - cidr.prefix()))
        .filter(|n| *n <= MAX_SPLIT)
        .ok_or(SubnetError::TooMany)?;
    // A single part can be all of IPv6, whose size does not fit a number.
    let step = if count == 1 { 0 } else { space.size(prefix) };
    let start = to_int(cidr.network());
    Ok((0..count).filter_map(|i| space.block(start + step * i as u128, prefix)).collect())
}

/// What is left of a range, as the fewest whole blocks, in address order. Used
/// ranges may overlap or lie outside; text that is not a range is ignored.
pub fn free_blocks<S: AsRef<str>>(
    range: &str,
    used: impl IntoIterator<Item = S>,
) -> Result<Vec<Cidr>, SubnetError> {
    let cidr: Cidr = range.parse()?;
    let space = Space::of(&cidr);
    Ok(space.blocks(&space.free(&cidr, used)))
}

/// The longest prefix with room for this many devices, keeping the network and
/// broadcast addresses back. `None` for no devices, or more than IPv4 holds.
pub fn prefix_for_hosts(hosts: u64) -> Option<u8> {
    (0..=30).rev().find(|p| hosts > 0 && (1u64 << (32 - p)) - 2 >= hosts)
}

/// A network to make room for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VlsmRequest {
    pub name: String,
    pub hosts: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VlsmAllocation {
    pub name: String,
    pub hosts: u64,
    pub cidr: Cidr,
    pub usable_hosts: u64,
    /// Addresses left over once every device has one.
    pub spare: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VlsmPlan {
    /// Largest first, which is the order they were placed in.
    pub allocations: Vec<VlsmAllocation>,
    /// Requests that did not fit, in the order they were given.
    pub unplaced: Vec<VlsmRequest>,
    pub free: Vec<Cidr>,
    pub used_addresses: u64,
    pub total_addresses: u64,
}

/// Fits networks into a range, biggest first, each at the lowest free place that
/// keeps clear of `reserved` ranges.
pub fn plan_vlsm<S: AsRef<str>>(
    range: &str,
    requests: &[VlsmRequest],
    reserved: impl IntoIterator<Item = S>,
) -> Result<VlsmPlan, SubnetError> {
    let cidr: Cidr = range.parse()?;
    if !cidr.is_ipv4() {
        return Err(SubnetError::NeedsIpv4);
    }
    let space = Space::of(&cidr);
    let mut free = space.free(&cidr, reserved);

    let mut order: Vec<(u8, usize)> =
        requests.iter().enumerate().filter_map(|(i, r)| Some((prefix_for_hosts(r.hosts)?, i))).collect();
    order.sort_unstable();

    let mut placed = vec![false; requests.len()];
    let mut plan = VlsmPlan::default();
    for (prefix, i) in order {
        let size = space.size(prefix);
        let fits = |&(start, last): &Interval| {
            let at = start.next_multiple_of(size);
            (at + size - 1 <= last).then_some(at)
        };
        let Some((slot, at)) = free.iter().enumerate().find_map(|(k, gap)| Some((k, fits(gap)?))) else {
            continue;
        };
        let (start, last) = free[slot];
        let before = (at > start).then(|| (start, at - 1));
        let after = (at + size - 1 < last).then_some((at + size, last));
        free.splice(slot..=slot, before.into_iter().chain(after));
        placed[i] = true;
        let request = &requests[i];
        let usable_hosts = (1u64 << (32 - prefix)) - 2;
        plan.allocations.extend(space.block(at, prefix).map(|cidr| VlsmAllocation {
            name: request.name.clone(),
            hosts: request.hosts,
            cidr,
            usable_hosts,
            spare: usable_hosts - request.hosts,
        }));
    }
    plan.unplaced =
        requests.iter().zip(placed).filter(|(_, placed)| !placed).map(|(r, _)| r.clone()).collect();
    let left: u128 = free.iter().map(|(start, last)| last - start + 1).sum();
    plan.total_addresses = 1u64 << (32 - cidr.prefix());
    plan.used_addresses = plan.total_addresses.saturating_sub(u64::try_from(left).unwrap_or(u64::MAX));
    plan.free = space.blocks(&free);
    Ok(plan)
}

/// The smallest single range that holds all of these. `None` for an empty list, an
/// invalid range, or a mix of IPv4 and IPv6.
pub fn summarise<S: AsRef<str>>(ranges: &[S]) -> Option<Cidr> {
    let ranges: Vec<Cidr> = ranges.iter().map(|r| Cidr::parse(r.as_ref())).collect::<Option<_>>()?;
    let first = ranges.first()?;
    (0..=first.prefix())
        .rev()
        .filter_map(|prefix| Cidr::new(first.network(), prefix))
        .find(|whole| ranges.iter().all(|r| whole.contains(r.network()) && whole.contains(r.last())))
}

/// Adds calculated ranges to the IP plan and returns their ids. A range the plan
/// already has is left alone.
pub fn add_subnets(doc: &mut Document, ranges: &[(String, Cidr)]) -> Vec<Id> {
    let mut have: Vec<Cidr> = doc.subnets.iter().filter_map(|s| Cidr::parse(&s.cidr)).collect();
    let mut added = Vec::new();
    for (name, cidr) in ranges {
        if have.contains(cidr) {
            continue;
        }
        have.push(*cidr);
        let mut subnet = Subnet::new(cidr.to_string());
        subnet.name = Some(name.trim().to_owned()).filter(|n| !n.is_empty());
        added.push(subnet.id.clone());
        doc.subnets.insert(subnet);
    }
    added
}

/// First and last address, both included, so the end of IPv6 needs no extra bit.
type Interval = (u128, u128);

/// One address family's number line.
struct Space {
    bits: u8,
    ipv4: bool,
}

impl Space {
    fn of(cidr: &Cidr) -> Self {
        Self { bits: if cidr.is_ipv4() { 32 } else { 128 }, ipv4: cidr.is_ipv4() }
    }

    /// Addresses in a block. Only /0 of IPv6 does not fit, and saturates.
    fn size(&self, prefix: u8) -> u128 {
        1u128.checked_shl(u32::from(self.bits - prefix)).unwrap_or(u128::MAX)
    }

    fn block(&self, start: u128, prefix: u8) -> Option<Cidr> {
        let ip =
            if self.ipv4 { IpAddr::V4(u32::try_from(start).ok()?.into()) } else { IpAddr::V6(start.into()) };
        Cidr::new(ip, prefix)
    }

    /// The gaps in `parent` between the used ranges.
    fn free<S: AsRef<str>>(&self, parent: &Cidr, used: impl IntoIterator<Item = S>) -> Vec<Interval> {
        let (start, end) = (to_int(parent.network()), to_int(parent.last()));
        let mut used: Vec<Interval> = used
            .into_iter()
            .filter_map(|text| Cidr::parse(text.as_ref()))
            .filter(|c| c.overlaps(parent))
            .map(|c| (to_int(c.network()).max(start), to_int(c.last()).min(end)))
            .collect();
        used.sort_unstable();
        let mut free = Vec::new();
        let mut next = Some(start);
        for (low, high) in used {
            let Some(from) = next else { break };
            if low > from {
                free.push((from, low - 1));
            }
            next = high.checked_add(1).map(|after| after.max(from)).filter(|n| *n <= end);
        }
        free.extend(next.map(|from| (from, end)));
        free
    }

    /// The fewest aligned blocks covering these intervals exactly.
    fn blocks(&self, intervals: &[Interval]) -> Vec<Cidr> {
        let mut out = Vec::new();
        for &(start, last) in intervals {
            let mut next = Some(start);
            while let Some(at) = next.filter(|at| *at <= last) {
                let fits = |bits: u32| {
                    let span = 1u128.checked_shl(bits).map_or(u128::MAX, |s| s - 1);
                    at & span == 0 && last - at >= span
                };
                let bits = (0..=u32::from(self.bits)).rev().find(|b| fits(*b)).unwrap_or(0);
                out.extend(self.block(at, self.bits - bits as u8));
                next = 1u128.checked_shl(bits).and_then(|size| at.checked_add(size));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Random;

    const NONE: [&str; 0] = [];

    fn show(ranges: &[Cidr]) -> Vec<String> {
        ranges.iter().map(Cidr::to_string).collect()
    }

    fn requests(list: &[(&str, u64)]) -> Vec<VlsmRequest> {
        list.iter().map(|(name, hosts)| VlsmRequest { name: (*name).into(), hosts: *hosts }).collect()
    }

    fn placed(plan: &VlsmPlan) -> Vec<(&str, String)> {
        plan.allocations.iter().map(|a| (a.name.as_str(), a.cidr.to_string())).collect()
    }

    #[test]
    fn calculates_every_size_of_range() {
        // range, broadcast, mask, wildcard, first, last, usable, total
        let cases = [
            "10.0.0.37/24 10.0.0.255 255.255.255.0 0.0.0.255 10.0.0.1 10.0.0.254 254 256",
            "10.0.0.0/30 10.0.0.3 255.255.255.252 0.0.0.3 10.0.0.1 10.0.0.2 2 4",
            "10.0.0.0/31 - 255.255.255.254 0.0.0.1 10.0.0.0 10.0.0.1 2 2",
            "10.0.0.5/32 - 255.255.255.255 0.0.0.0 10.0.0.5 10.0.0.5 1 1",
            "0.0.0.0/0 255.255.255.255 0.0.0.0 255.255.255.255 0.0.0.1 255.255.255.254 4294967294 4294967296",
            "2001:db8::/64 - - - 2001:db8::1 2001:db8::ffff:ffff:ffff:ffff 18446744073709551615 18446744073709551616",
        ];
        for case in cases {
            let want: Vec<&str> = case.split(' ').collect();
            let i = calculate(want[0]).unwrap();
            let text = |ip: Option<IpAddr>| ip.map_or("-".into(), |ip| ip.to_string());
            let got = [
                text(i.broadcast),
                text(i.netmask),
                text(i.wildcard),
                i.first_host.to_string(),
                i.last_host.to_string(),
                i.usable_hosts.to_string(),
                i.total_addresses.to_string(),
            ];
            assert_eq!(got, want[1..], "{case}");
        }
        assert_eq!(calculate("10.0.0.37/24").unwrap().cidr.to_string(), "10.0.0.0/24");
        assert_eq!(
            calculate("10.0.0.0").unwrap_err().to_string(),
            "This is not an address range. Write it like 10.0.0.0/24."
        );
    }

    #[test]
    fn splits_into_equal_parts() {
        let quarters = ["10.0.0.0/26", "10.0.0.64/26", "10.0.0.128/26", "10.0.0.192/26"];
        assert_eq!(show(&split("10.0.0.0/24", 26).unwrap()), quarters);
        assert_eq!(show(&split("10.0.0.9/24", 24).unwrap()), ["10.0.0.0/24"]);
        assert_eq!(show(&split("0.0.0.0/0", 1).unwrap()), ["0.0.0.0/1", "128.0.0.0/1"]);
        assert_eq!(show(&split("2001:db8::/32", 33).unwrap()), ["2001:db8::/33", "2001:db8:8000::/33"]);
        assert_eq!(show(&split("::/0", 0).unwrap()), ["::/0"]);
        assert_eq!(split("10.0.0.0/22", 32).unwrap().len(), 1024);
    }

    #[test]
    fn a_split_that_makes_no_sense_says_what_would() {
        assert_eq!(split("10.0.0.0/21", 32), Err(SubnetError::TooMany));
        assert_eq!(split("::/0", 128), Err(SubnetError::TooMany));
        assert_eq!(
            split("10.0.0.0/24", 23).unwrap_err().to_string(),
            "Use a prefix from /24 to /32 to split this range."
        );
        assert!(split("10.0.0.0/24", 33).is_err());
    }

    #[test]
    fn free_space_is_the_fewest_blocks() {
        let free = |range: &str, used: &[&str]| show(&free_blocks(range, used).unwrap());
        assert_eq!(free("10.0.0.0/24", &[]), ["10.0.0.0/24"]);
        assert_eq!(free("10.0.0.0/24", &["10.0.0.64/26"]), ["10.0.0.0/26", "10.0.0.128/25"]);
        assert_eq!(
            free("10.0.0.0/24", &["10.0.0.0/30", "10.0.0.240/28"]),
            [
                "10.0.0.4/30",
                "10.0.0.8/29",
                "10.0.0.16/28",
                "10.0.0.32/27",
                "10.0.0.64/26",
                "10.0.0.128/26",
                "10.0.0.192/27",
                "10.0.0.224/28"
            ]
        );
        let overlapping = ["10.0.0.0/25", "10.0.0.0/26", "10.0.0.0/25", "10.0.0.64/26"];
        assert_eq!(free("10.0.0.0/24", &overlapping), ["10.0.0.128/25"]);
        assert_eq!(free("10.0.0.0/24", &["192.168.0.0/16", "bad", "2001:db8::/32"]), ["10.0.0.0/24"]);
        assert_eq!(free("10.0.0.0/24", &["10.0.0.0/16"]), NONE);
        assert_eq!(free("0.0.0.0/0", &["0.0.0.0/1"]), ["128.0.0.0/1"]);
        assert_eq!(free("0.0.0.0/0", &["255.255.255.255/32"]).len(), 32);
        assert_eq!(free("::/0", &[]), ["::/0"]);
        assert_eq!(free("::/0", &["8000::/1"]), ["::/1"]);
        assert!(free_blocks("nope", NONE).is_err());
    }

    #[test]
    fn sizes_a_network_for_its_devices() {
        for (hosts, prefix) in [(1, 30), (2, 30), (3, 29), (6, 29), (7, 28), (254, 24), (255, 23)] {
            assert_eq!(prefix_for_hosts(hosts), Some(prefix), "{hosts}");
        }
        assert_eq!(prefix_for_hosts((1 << 32) - 2), Some(0));
        assert_eq!(prefix_for_hosts(0), None);
        assert_eq!(prefix_for_hosts(u64::MAX), None);
    }

    #[test]
    fn plans_the_textbook_example() {
        let want = requests(&[("C", 25), ("A", 100), ("E", 2), ("B", 50), ("D", 10)]);
        let plan = plan_vlsm("192.168.1.0/24", &want, NONE).unwrap();
        let expected = [
            ("A", "192.168.1.0/25"),
            ("B", "192.168.1.128/26"),
            ("C", "192.168.1.192/27"),
            ("D", "192.168.1.224/28"),
            ("E", "192.168.1.240/30"),
        ];
        assert_eq!(placed(&plan), expected.map(|(n, c)| (n, c.to_owned())));
        assert_eq!(show(&plan.free), ["192.168.1.244/30", "192.168.1.248/29"]);
        assert_eq!((plan.used_addresses, plan.total_addresses), (244, 256));
        assert_eq!((plan.allocations[0].usable_hosts, plan.allocations[0].spare), (126, 26));
    }

    #[test]
    fn plans_around_reserved_ranges() {
        let plan =
            plan_vlsm("10.0.0.0/24", &requests(&[("big", 100), ("small", 10)]), ["10.0.0.0/28", "junk"])
                .unwrap();
        assert_eq!(
            placed(&plan),
            [("big", "10.0.0.128/25".to_owned()), ("small", "10.0.0.16/28".to_owned())]
        );
        let full = plan_vlsm("192.168.1.0/24", &requests(&[("A", 5)]), ["192.168.0.0/16"]).unwrap();
        assert_eq!((full.unplaced.len(), full.used_addresses), (1, 256));
    }

    #[test]
    fn what_does_not_fit_is_listed_in_order() {
        let want = requests(&[("big", 200), ("also", 200), ("none", 0), ("tiny", 2)]);
        let plan = plan_vlsm("192.168.1.0/24", &want, NONE).unwrap();
        assert_eq!(placed(&plan).len(), 1);
        assert_eq!(
            plan.unplaced.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            ["also", "none", "tiny"]
        );
        assert_eq!(plan_vlsm("2001:db8::/32", &want, NONE), Err(SubnetError::NeedsIpv4));
        assert!(plan_vlsm("10.0.0.0/24", &[], NONE).unwrap().allocations.is_empty());
    }

    #[test]
    fn a_plan_tiles_its_range_exactly() {
        for seed in 1..=300 {
            let mut r = Random(seed);
            let prefix = 16 + r.below(9) as u8;
            let parent = format!("10.{}.0.0/{prefix}", r.below(200));
            let whole = Cidr::parse(&parent).unwrap();
            let mut reserved: Vec<String> = (0..r.below(6))
                .map(|_| {
                    let at = to_int(whole.network()) as u32 + r.below(1 << (32 - prefix)) as u32;
                    format!(
                        "{}/{}",
                        std::net::Ipv4Addr::from(at),
                        usize::from(prefix) + r.below(31 - usize::from(prefix))
                    )
                })
                .collect();
            reserved.push("172.16.0.0/12".into());
            let want: Vec<VlsmRequest> = (0..1 + r.below(8))
                .map(|i| VlsmRequest { name: format!("r{i}"), hosts: 1 + r.below(2000) as u64 })
                .collect();
            let plan = plan_vlsm(&parent, &want, &reserved).unwrap();
            assert_eq!(plan.allocations.len() + plan.unplaced.len(), want.len());

            let made: Vec<Cidr> =
                plan.allocations.iter().map(|a| a.cidr).chain(plan.free.iter().copied()).collect();
            let taken: Vec<Cidr> = reserved.iter().map(|c| Cidr::parse(c).unwrap()).collect();
            for (i, a) in made.iter().enumerate() {
                assert!(whole.contains(a.network()) && whole.contains(a.last()), "seed {seed}");
                assert!(!made[i + 1..].iter().chain(&taken).any(|b| a.overlaps(b)), "seed {seed}");
            }
            let size = |c: &Cidr| 1u64 << (32 - c.prefix());
            assert_eq!(plan.free.iter().map(size).sum::<u64>(), plan.total_addresses - plan.used_addresses);
            // Everything not made is reserved: filling both leaves nothing free.
            let all: Vec<String> = made.iter().map(Cidr::to_string).chain(reserved).collect();
            assert!(free_blocks(&parent, all).unwrap().is_empty(), "seed {seed}");
            assert!(plan.allocations.iter().all(|a| a.usable_hosts >= a.hosts));
        }
    }

    #[test]
    fn summarises_to_the_smallest_range() {
        let sum = |list: &[&str]| summarise(list).map(|c| c.to_string());
        assert_eq!(sum(&["192.168.0.0/24", "192.168.1.0/24"]).as_deref(), Some("192.168.0.0/23"));
        assert_eq!(sum(&["192.168.0.0/24", "192.168.3.0/24"]).as_deref(), Some("192.168.0.0/22"));
        assert_eq!(sum(&["10.0.1.0/24", "10.0.0.0/16"]).as_deref(), Some("10.0.0.0/16"));
        assert_eq!(sum(&["0.0.0.0/32", "255.255.255.255/32"]).as_deref(), Some("0.0.0.0/0"));
        assert_eq!(sum(&["10.0.0.9/24"]).as_deref(), Some("10.0.0.0/24"));
        assert_eq!(
            (sum(&[]), sum(&["10.0.0.0/24", "bad"]), sum(&["10.0.0.0/8", "::/0"])),
            (None, None, None)
        );
    }

    #[test]
    fn adding_a_plan_skips_ranges_already_there() {
        let mut doc = Document::new("Plan");
        doc.subnets.insert(Subnet::new("10.0.0.0/25"));
        let parts = split("10.0.0.0/24", 25).unwrap();
        let named: Vec<(String, Cidr)> = parts.into_iter().map(|c| ("Half".into(), c)).collect();
        assert_eq!(add_subnets(&mut doc, &named).len(), 1);
        assert_eq!(doc.subnets.at(1).unwrap().cidr, "10.0.0.128/25");
    }
}
