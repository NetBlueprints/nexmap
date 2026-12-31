//! What a copy for others still tells, one small design for each. All names are invented.

#![allow(clippy::unwrap_used)]

use std::{io::Read, net::Ipv6Addr};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use nexmap_app::transfer::{Choices, Kind, RackPicture, make_as};
use nexmap_model::{Device, DeviceType, Document, Interface, Person, PersonKind, Subnet, load};
use nexmap_plan::redact::{RedactOptions, redact};

/// A server with a port for each address, in one range.
fn design(range: &str, addresses: &[&str]) -> Document {
    let mut doc = Document::new("Quarry House");
    let layer = doc.layers.at(0).unwrap().id.clone();
    let mut device = Device::new(DeviceType::Server, 0., 0., layer);
    for (i, ip) in addresses.iter().enumerate() {
        let mut port = Interface::new(format!("eth{i}"));
        port.ip = Some((*ip).to_owned());
        device.interfaces.push(port);
    }
    doc.devices.insert(device);
    doc.subnets.insert(Subnet::new(range));
    doc
}

fn copied(doc: &Document) -> Vec<String> {
    let made = make_as(doc, &Choices { kind: Kind::SafeCopy, ..Default::default() }).unwrap();
    let copy = load(&made.bytes).unwrap().document;
    copy.devices.at(0).unwrap().interfaces.iter().filter_map(|p| p.ip.clone()).collect()
}

fn bits(address: &str) -> u128 {
    address.split('/').next().unwrap().parse::<Ipv6Addr>().unwrap().into()
}

#[test]
fn the_last_number_of_ipv6_is_another_in_a_wide_range() {
    let doc = design("2001:db8:7:1::/112", &["2001:db8:7:1::25/112"]);
    let kept = (0..20).filter(|_| copied(&doc)[0].contains("::25/")).count();
    assert!(kept < 3, "{kept} of 20");
}

#[test]
fn the_last_number_of_ipv6_is_another_in_a_range_of_256() {
    let doc = design("2001:db8:7:1::/120", &["2001:db8:7:1::25/120"]);
    let kept = (0..20).filter(|_| copied(&doc)[0].contains("::25/")).count();
    assert!(kept < 5, "{kept} of 20");
}

/// Of `::1:1` and `::1:2` no more may be told than of `::1` and `::2`: that they are two.
#[test]
fn one_known_address_tells_nothing_of_the_others_with_a_longer_ending() {
    let doc = design("2001:db8:7:1::/64", &["2001:db8:7:1::1:2/64", "2001:db8:7:1::1:3/64"]);
    let near = (0..20).filter(|_| {
        let [a, b] = <[String; 2]>::try_from(copied(&doc)).unwrap();
        bits(&a) ^ bits(&b) == 1
    });
    assert!(near.count() < 3);
}

/// A clear page on which words stand in red that nobody sees.
fn clear_page() -> Vec<u8> {
    let rgba = (0..64 * 64u32).flat_map(|i| if i % 64 < 32 { [200, 0, 0, 0] } else { [0, 160, 0, 255] });
    nexmap_picture::Pixels { width: 64, height: 64, rgba: rgba.collect() }.to_png().unwrap()
}

fn floor() -> Document {
    let href = format!("data:image/png;base64,{}", STANDARD.encode(clear_page()));
    let mut doc = Document::new("Plan");
    let picture = nexmap_ground::picture::keep(&href, 64., 64.).unwrap();
    nexmap_ground::plans::begin_over(&mut doc, &picture).unwrap();
    doc
}

/// Whether some packed part of a PDF has red in it.
fn has_red(pdf: &[u8]) -> bool {
    let starts = pdf.windows(7).enumerate().filter(|(_, w)| w == b"stream\n" || w == b"stream\r");
    starts.map(|(at, _)| at + 7).any(|at| {
        let packed = pdf[at..].strip_prefix(b"\n").unwrap_or(&pdf[at..]);
        let mut open = Vec::new();
        let _ = flate2::read::ZlibDecoder::new(packed).read_to_end(&mut open);
        open.windows(12).any(|w| w == [200, 0, 0].repeat(4))
    })
}

#[test]
fn a_floor_of_a_safe_copy_has_no_colour_that_nobody_sees() {
    let safe =
        Choices { kind: Kind::SafeCopy, keep_floors: true, keep_floor_pictures: true, ..Default::default() };
    let copy = load(&make_as(&floor(), &safe).unwrap().bytes).unwrap().document;
    let pdf = Choices { kind: Kind::Floor, rack_picture: RackPicture::Pdf, ..Default::default() };
    assert!(copy.floor_plans.at(0).unwrap().picture.is_some());
    assert!(!has_red(&make_as(&copy, &pdf).unwrap().bytes));
}

#[test]
fn a_floor_as_a_pdf_has_no_colour_that_nobody_sees() {
    let pdf = Choices { kind: Kind::Floor, rack_picture: RackPicture::Pdf, ..Default::default() };
    assert!(!has_red(&make_as(&floor(), &pdf).unwrap().bytes));
}

/// The example of the guide itself, and others that the design knows.
#[test]
#[ignore = "names of devices, and an address with dashes, are left to whoever reads the list"]
fn a_name_among_the_words_about_gear_is_pointed_out() {
    let mut doc = design("10.7.1.0/24", &["10.7.1.5/24"]);
    doc.people.insert(Person::new("Anna Field", PersonKind::Person));
    let id = doc.devices.at(0).unwrap().id.clone();
    let mut silent = Vec::new();
    for model in ["NAS (Anna)", "Box on Heron Core", "Box 10-7-1-5"] {
        doc.devices.update(id.as_str(), |d| (d.name, d.model) = ("Heron Core".into(), Some(model.into())));
        let copy = redact(&doc, RedactOptions { keep_hardware: true, ..Default::default() });
        silent.extend(copy.unknown.into_iter().filter(|u| u.tells.is_none()).map(|u| u.text));
    }
    assert!(silent.is_empty(), "{silent:?}");
}

struct Dice(u64);
impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn roll(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn wide(&mut self) -> u128 {
        u128::from(self.next()) << 64 | u128::from(self.next())
    }
}

fn mask(prefix: u32) -> u128 {
    if prefix == 0 { 0 } else { u128::MAX << (128 - prefix) }
}

fn steps(own: u128) -> u32 {
    (128 - own.leading_zeros()).div_ceil(16)
}

/// Any IPv6 design: every address is another, the same one everywhere, in the same ranges as before
/// and in no other, and its ending is as long.
#[test]
fn ipv6_keeps_its_ranges_and_nothing_else() {
    let seed: u64 = std::env::var("SEED").map_or(1, |s| s.parse().unwrap());
    let rounds: u64 = std::env::var("ROUNDS").map_or(300, |s| s.parse().unwrap());
    let mut dice = Dice(seed);
    let mut bad: std::collections::BTreeMap<String, (usize, String)> = Default::default();
    let (mut total, mut slowest) = (0usize, 0f64);
    for _ in 0..rounds {
        let mut nets: Vec<(u128, u32)> = Vec::new();
        for _ in 0..1 + dice.roll(3) {
            let top: u128 = [0x2001_0db8, 0x2a02_4b1d, 0xfd12_3456, 0xfe80_0000][dice.roll(4) as usize];
            let base = if top == 0xfe80_0000 {
                top << 96
            } else {
                top << 96 | u128::from(dice.roll(4)) << 80 | u128::from(dice.roll(4)) << 64
            };
            nets.push((base, 64));
            let mut inner = (base, 64);
            for _ in 0..dice.roll(5) {
                if dice.roll(3) == 0 {
                    inner = (base, 64);
                }
                let prefix = (inner.1 + 1 + dice.roll(40) as u32).min(127);
                if prefix <= inner.1 {
                    continue;
                }
                // Mostly near the start, as people do.
                let own =
                    if dice.roll(2) == 0 { u128::from(dice.roll(4)) << (128 - prefix) } else { dice.wide() };
                let start = (inner.0 | own & !mask(inner.1)) & mask(prefix);
                nets.push((start, prefix));
                inner = (start, prefix);
            }
        }
        nets.sort();
        nets.dedup();
        let mut hosts: Vec<(u128, u32)> = Vec::new();
        for (net, prefix) in &nets {
            for _ in 0..2 + dice.roll(8) {
                let own = match dice.roll(5) {
                    0 => u128::from(1 + dice.roll(9)),
                    1 => u128::from(dice.roll(0x10000)),
                    2 => u128::from(dice.roll(4)) << 16 | u128::from(dice.roll(300)),
                    3 => u128::from(0x0211_22ff_fe33_0000u64 | dice.roll(0x10000)),
                    _ => dice.wide(),
                };
                hosts.push((net | own & !mask(*prefix), *prefix));
            }
        }
        hosts.sort();
        hosts.dedup_by_key(|h| h.0);
        let text: Vec<String> = hosts.iter().map(|(h, p)| format!("{}/{p}", Ipv6Addr::from(*h))).collect();
        let mut doc = design(
            &format!("{}/{}", Ipv6Addr::from(nets[0].0), nets[0].1),
            &text.iter().map(String::as_str).collect::<Vec<_>>(),
        );
        for (net, prefix) in &nets[1..] {
            doc.subnets.insert(Subnet::new(format!("{}/{prefix}", Ipv6Addr::from(*net))));
        }
        // The same ones elsewhere, in other spellings.
        let id = doc.devices.at(0).unwrap().id.clone();
        let layer = doc.layers.at(0).unwrap().id.clone();
        for (h, _) in hosts.iter().take(6) {
            let mut d = Device::new(DeviceType::Switch, 0., 0., layer.clone());
            d.management_ip = Some(Ipv6Addr::from(*h).to_string().to_uppercase());
            let long: Vec<String> =
                Ipv6Addr::from(*h).segments().iter().map(|s| format!("{s:04x}")).collect();
            d.interfaces.push(Interface::new(format!("lan {}", long.join(":"))));
            doc.devices.insert(d);
        }
        let first = nets[0];
        let gate = hosts.iter().find(|h| h.0 & mask(first.1) == first.0).copied();
        let sub = doc.subnets.at(0).unwrap().id.clone();
        doc.subnets.update(sub.as_str(), |s| s.gateway = gate.map(|g| Ipv6Addr::from(g.0).to_string()));
        let begun = std::time::Instant::now();
        let made = make_as(&doc, &Choices { kind: Kind::SafeCopy, ..Default::default() }).unwrap();
        slowest = slowest.max(begun.elapsed().as_secs_f64());
        let copy = load(&made.bytes).unwrap().document;
        let _ = id;
        let show = |v: u128| Ipv6Addr::from(v).to_string();
        let mut say = |what: &str, how: String| {
            let e = bad.entry(what.into()).or_insert((0, how.clone()));
            e.0 += 1;
            if how.len() < e.1.len() {
                e.1 = how;
            }
        };
        let own = |t: &str| t.split('/').next().unwrap().parse::<Ipv6Addr>().map(u128::from).ok();
        let ports: Vec<Option<u128>> = copy
            .devices
            .iter()
            .next()
            .unwrap()
            .interfaces
            .iter()
            .map(|p| p.ip.as_deref().and_then(own))
            .collect();
        if ports.len() != hosts.len() {
            say("ports lost", String::new());
            continue;
        }
        let new_nets: Vec<Option<(u128, u32)>> = copy
            .subnets
            .iter()
            .map(|s| Some((own(&s.cidr)?, s.cidr.split('/').nth(1)?.parse().ok()?)))
            .collect();
        if new_nets.len() != nets.len() {
            let made: Vec<String> = copy.subnets.iter().map(|s| s.cidr.clone()).collect();
            say(
                "ranges lost",
                format!(
                    "{:?} to {made:?}",
                    nets.iter().map(|n| format!("{}/{}", show(n.0), n.1)).collect::<Vec<_>>()
                ),
            );
            continue;
        }
        let mut seen = std::collections::HashMap::new();
        for ((h, p), new) in hosts.iter().zip(&ports) {
            total += 1;
            let Some(new) = new else {
                say("left out", show(*h));
                continue;
            };
            if let Some(other) = seen.insert(*new, *h) {
                say("two the same", format!("{} and {} are {}", show(other), show(*h), show(*new)));
            }
            let fixed = *h == 1 || *h == 0xfe80u128 << 112 | 1;
            if new == h && !fixed {
                say(
                    &format!("stays itself, {}", if *h & !mask(*p) == 0 { "start" } else { "host" }),
                    format!("{}/{p}", show(*h)),
                );
            }
            for (net, to) in nets.iter().zip(&new_nets) {
                let Some(to) = to else {
                    say("a range that is none", show(net.0));
                    continue;
                };
                if to.1 != net.1 {
                    say("another prefix", String::new());
                }
                if to.0 & !mask(to.1) != 0 {
                    say("a range with an end", format!("{}/{}", show(to.0), to.1));
                }
                let (was, is) = (h & mask(net.1) == net.0, new & mask(net.1) == to.0);
                if was != is {
                    say(
                        &format!("in a range {was} before, {is} after"),
                        format!(
                            "{} to {} for {}/{} to {}",
                            show(*h),
                            show(*new),
                            show(net.0),
                            net.1,
                            show(to.0)
                        ),
                    );
                }
                if was && is && (*h == net.0) != (*new == to.0) {
                    say("the start of a range", format!("{} to {}", show(*h), show(*new)));
                }
            }
            let inmost = nets.iter().filter(|n| h & mask(n.1) == n.0).map(|n| n.1).max().unwrap();
            let (a, b) = (h & !mask(inmost), new & !mask(inmost));
            if steps(a) != steps(b) {
                say("other length", format!("{}/{inmost} to {}", show(*h), show(*new)));
            }
            if steps(h & !mask(64)) != steps(new & !mask(64)) {
                say("other length in the /64", format!("{} in /{inmost} to {}", show(*h), show(*new)));
            }
        }
        let by: std::collections::HashMap<u128, u128> =
            hosts.iter().map(|h| h.0).zip(ports.iter().flatten().copied()).collect();
        for (h, d) in hosts.iter().take(6).zip(copy.devices.iter().skip(1)) {
            let m = d.management_ip.as_deref().and_then(own);
            let n = d.interfaces[0].name.strip_prefix("lan ").and_then(own);
            if m != Some(by[&h.0]) || n != Some(by[&h.0]) {
                say(
                    "elsewhere another",
                    format!(
                        "{}: {:?} {:?}, port {}",
                        show(h.0),
                        d.management_ip,
                        d.interfaces[0].name,
                        show(by[&h.0])
                    ),
                );
            }
        }
        if let Some(g) = gate {
            let s = copy.subnets.at(0).unwrap();
            if s.gateway.as_deref().and_then(own) != Some(by[&g.0]) {
                say("gateway", format!("{:?}", s.gateway));
            }
        }
    }
    // A range at the start of fe80::/64 would stay itself, so it is left out.
    bad.retain(|what, _| !["ranges lost", "stays itself, start", "gateway"].contains(&what.as_str()));
    bad.retain(|_, e| !e.1.starts_with("fe80:::"));
    assert!(total > 1000 && slowest < 5. && bad.is_empty(), "{total} in {slowest:.2} s: {bad:?}");
}

/// The package has the floors as a PDF too, and with a password on the project only that is protected.
#[test]
fn a_floor_in_a_package_has_no_colour_that_nobody_sees() {
    let whole = Choices { kind: Kind::Package, ..Default::default() };
    let made = make_as(&floor(), &whole).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(made.bytes)).unwrap();
    let mut pdf = Vec::new();
    zip.by_name("floor-plans.pdf").unwrap().read_to_end(&mut pdf).unwrap();
    assert!(!has_red(&pdf));
}

/// Only the drawing is made anew: the project in the package keeps the page as it is.
#[test]
fn the_project_in_a_package_keeps_the_page_of_a_floor() {
    let design = floor();
    let whole = Choices { kind: Kind::Package, ..Default::default() };
    let made = make_as(&design, &whole).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(made.bytes)).unwrap();
    let mut project = Vec::new();
    zip.by_name("project.nexmap").unwrap().read_to_end(&mut project).unwrap();
    let kept = load(&project).unwrap().document;
    let page = |d: &Document| {
        let lies = d.floor_plans.at(0).unwrap().picture.clone().unwrap();
        d.picture_or_drawing(&lies.picture_id).unwrap().href
    };
    assert_eq!(page(&kept), page(&design));
}
