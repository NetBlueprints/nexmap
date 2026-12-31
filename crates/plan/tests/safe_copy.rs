//! What a safe copy must not hold: anything of the original that says whose it is, not even by
//! chance. Every value of a design is looked for in its copies, many times over, as the new
//! addresses are drawn at random.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::{
    collections::{BTreeSet, HashSet},
    net::IpAddr,
};

use nexmap_engine::ip::{Cidr, parse_ip, parse_ip_with_prefix};
use nexmap_model::*;
use nexmap_plan::{
    redact::{RedactOptions, Redacted, redact},
    templates,
};
use serde_json::Value;

#[path = "../../model/tests/support/maximal.rs"]
#[allow(dead_code)]
mod maximal;

/// Fields that stay on purpose if they hold what belongs there, by where they are in the file.
const STAYS: &[&str] = &[
    // Which program made the file, and which format it has.
    ".$schema",
    ".appVersion",
    ".madeWith",
    ".project.units",
    // How much a part holds, if that is all it says.
    ".devices.hardware.size",
    // Words of NexMap's own, from a fixed list each.
    ".devices.kind",
    ".devices.type",
    ".devices.look",
    ".devices.mount",
    ".devices.side",
    ".devices.bay",
    ".devices.rackAccessory",
    ".devices.topologyRole",
    ".devices.airflow",
    ".devices.powerFeed",
    ".devices.status",
    ".devices.redundancy",
    ".devices.hardware.kind",
    ".devices.parts.kind",
    ".devices.parts.side",
    ".devices.parts.feed",
    ".devices.interfaces.side",
    ".devices.interfaces.module",
    ".links.kind",
    ".links.mode",
    ".links.arrow",
    ".links.style",
    ".links.routing",
    ".objects.kind",
    ".objects.shape",
    ".locations.kind",
    ".racks.postType",
    ".rackCables.kind",
    ".views.projection",
    ".spots.what.kind",
    // What reads as a port, a kind of cable, a speed, VLAN numbers, a channel or a colour.
    ".devices.interfaces.name",
    ".devices.interfaces.kind",
    ".devices.interfaces.speed",
    ".links.sourceInterface",
    ".links.targetInterface",
    ".links.linkType",
    ".links.bandwidth",
    ".links.speedDown",
    ".links.speedUp",
    ".links.vlan",
    ".links.nativeVlan",
    ".links.lacp",
    ".links.color",
    ".objects.fill",
    ".objects.stroke",
    ".locations.color",
    ".vlans.color",
    ".rackCables.color",
];

/// Addresses that mean the same everywhere, and ranges as wide as all private addresses of a kind.
const SAYS_NOTHING: &[&str] = &[
    "0.0.0.0",
    "127.0.0.1",
    "::",
    "::1",
    "fe80::1",
    "0.0.0.0/0",
    "::/0",
    "10.0.0.0/8",
    "172.16.0.0/12",
    "192.168.0.0/16",
    "100.64.0.0/10",
    "169.254.0.0/16",
    "127.0.0.0/8",
    "fd00::/8",
    "fe80::/64",
    "2001:db8::/32",
];

fn strings<'a>(value: &'a Value, path: &str, out: &mut Vec<(String, &'a str)>) {
    match value {
        Value::String(s) => out.push((path.to_owned(), s)),
        Value::Array(items) => items.iter().for_each(|v| strings(v, path, out)),
        Value::Object(map) => map.iter().for_each(|(k, v)| strings(v, &format!("{path}.{k}"), out)),
        _ => {}
    }
}

/// Every address and range in a text, wherever it stands in it.
fn addresses(text: &str) -> Vec<String> {
    let part = |c: char| c.is_ascii_hexdigit() || matches!(c, '.' | ':' | '/');
    let found = text.split(|c| !part(c)).filter(|t| t.contains(['.', ':'])).flat_map(|token| {
        let token = token.trim_end_matches(['.', '/']);
        let v4 = token.trim_start_matches(|c: char| !c.is_ascii_digit());
        let bare = |t: &str| parse_ip(t).map(|ip| vec![ip.to_string()]);
        let ranged = |t: &str| {
            let (ip, prefix) = parse_ip_with_prefix(t)?;
            let range = Cidr::new(ip, prefix)?;
            let host = (range.network() != ip).then(|| ip.to_string());
            Some(host.into_iter().chain([range.to_string()]).collect())
        };
        let at_port = |t: &str| t.split_once(':').and_then(|(ip, _)| bare(ip));
        [token, v4]
            .iter()
            .find_map(|t| bare(t).or_else(|| ranged(t)).or_else(|| at_port(t)))
            .unwrap_or_default()
    });
    found.collect()
}

/// What the program calls things by itself.
fn is_our_word(text: &str) -> bool {
    // The first ones are also parts of the names of types, such as "Cloud subnet".
    const OWN: &str = "subnet internet object link site building floor row room rack zone layer view port";
    let types = DeviceType::ALL.iter().map(|t| nexmap_plan::text::type_label(t).to_lowercase());
    OWN.split(' ').any(|own| own == text)
        || types.chain(DeviceType::ALL.iter().map(|t| t.to_string())).any(|own| own == text)
}

/// Whether a name stands in a text, as words of its own. "Rack 1" is not in "Rack 12".
fn names(text: &str, name: &str) -> bool {
    let ends = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    text.match_indices(name)
        .any(|(at, _)| ends(text[..at].chars().last()) && ends(text[at + name.len()..].chars().next()))
}

/// A build that is not optimised is many times slower. Both draw enough for a mistake to show.
const DRAWS: usize = if cfg!(debug_assertions) { 40 } else { 400 };

struct Original {
    kept: HashSet<(String, String)>,
    private: BTreeSet<String>,
    addresses: HashSet<String>,
}

impl Original {
    fn of(doc: &Document) -> Self {
        let value = serde_json::to_value(doc).unwrap();
        let mut all = Vec::new();
        strings(&value, "", &mut all);
        let (kept, private): (Vec<_>, Vec<_>) =
            all.iter().partition(|(path, _)| STAYS.contains(&path.as_str()));
        let addresses = all.iter().flat_map(|(_, text)| addresses(text));
        Self {
            addresses: addresses.filter(|a| !SAYS_NOTHING.contains(&a.as_str())).collect(),
            kept: kept.into_iter().map(|(path, text)| (path.clone(), (*text).to_owned())).collect(),
            private: private
                .into_iter()
                .map(|(_, text)| text.trim().to_lowercase())
                .filter(|text| text.chars().count() > 2 && !addresses_only(text))
                .collect(),
        }
    }

    /// What of the original is in a copy.
    fn found_in(&self, copy: &Document) -> Vec<String> {
        let value = serde_json::to_value(copy).unwrap();
        let mut all = Vec::new();
        strings(&value, "", &mut all);
        let (mut found, mut looked_at) = (Vec::new(), HashSet::new());
        for (path, text) in all {
            let again = addresses(text).into_iter().filter(|a| self.addresses.contains(a));
            found.extend(again.map(|a| format!("{path}: address {a} in {text:?}")));
            // The pattern of a stay is tested below. Here it may only be what stood in that field.
            if self.kept.contains(&(path.clone(), text.to_owned())) {
                continue;
            }
            let (text, field) = (text.trim().to_lowercase(), path.rsplit('.').next().unwrap());
            // An id is 21 letters drawn at random, so only all of it can be somebody's.
            if field == "id" || field.ends_with("Id") || field.ends_with("Layers") || field == "throughTo" {
                found.extend(self.private.get(&text).map(|name| format!("{path}: {name:?}")));
            } else if looked_at.insert(text.clone()) {
                let own = |name: &&String| names(&text, name) && (text == **name || !is_our_word(name));
                // The version "4.2" is no part of the address 206.163.4.2, which was compared above.
                let number = |name: &&String| {
                    addresses_only(&text) && name.chars().all(|c| c.is_ascii_digit() || c == '.')
                };
                let own = self.private.iter().filter(own).filter(|name| !number(name));
                found.extend(own.map(|name| format!("{path}: {name:?} in {text:?}")));
            }
        }
        found
    }
}

/// Compared as addresses, not as text.
fn addresses_only(text: &str) -> bool {
    parse_ip(text).is_some() || parse_ip_with_prefix(text).is_some()
}

fn all_of_it() -> RedactOptions {
    RedactOptions { keep_hardware: true, keep_floor_plans: true, ..Default::default() }
}

/// Every ready-made design, and the one that uses every field there is.
fn designs() -> Vec<Document> {
    let ready = templates::TEMPLATES.iter().map(|t| templates::build(t.key).unwrap());
    ready.chain([maximal::maximal("Harbour House")]).collect()
}

#[test]
fn nothing_of_the_original_is_in_any_of_many_copies() {
    for doc in designs() {
        let original = Original::of(&doc);
        for _ in 0..DRAWS {
            let found = original.found_in(&redact(&doc, all_of_it()).document);
            assert!(found.is_empty(), "{}: {found:#?}", doc.project.name);
        }
    }
}

/// A design in which a range that is small enough to be drawn again often is.
fn crowded(ranges: impl IntoIterator<Item = String>) -> Document {
    let mut doc = Document::new("Crowded");
    let layer = doc.layers.at(0).unwrap().id.clone();
    for range in ranges {
        let gateway = Cidr::parse(&range).unwrap().hosts().first.to_string();
        let device = Device {
            management_ip: Some(gateway.clone()),
            ..Device::new(DeviceType::Router, 0., 0., layer.clone())
        };
        doc.devices.insert(device);
        doc.subnets.insert(Subnet { gateway: Some(gateway), ..Subnet::new(range) });
    }
    doc
}

fn hangs_together(was: &Document, copy: &Redacted) {
    let ips = |doc: &Document| -> Vec<Option<IpAddr>> {
        doc.devices.iter().map(|d| d.management_ip.as_deref().and_then(parse_ip)).collect()
    };
    let nets =
        |doc: &Document| -> Vec<Cidr> { doc.subnets.iter().filter_map(|s| Cidr::parse(&s.cidr)).collect() };
    let (old, new, from, to) = (ips(was), ips(&copy.document), nets(was), nets(&copy.document));
    assert_eq!((copy.dropped.addresses, from.len()), (0, to.len()));
    for (a, b) in from.iter().zip(&to) {
        for (x, y) in old.iter().zip(&new) {
            assert_eq!(a.contains(x.unwrap()), b.contains(y.unwrap()), "{a} {b} {x:?} {y:?}");
        }
        for (c, d) in from.iter().zip(&to).filter(|(c, _)| c.prefix() >= a.prefix()) {
            assert_eq!(a.contains(c.network()), b.contains(d.network()), "{a} {b} {c} {d}");
        }
    }
}

/// The more of a private range is in use, the likelier a number of it is drawn again.
#[test]
fn addresses_are_new_and_belong_together_however_many_there_are() {
    let spread = |n: usize| (0..n).map(move |i| format!("192.168.{}.0/24", i * 97 % 256));
    let wide = (0..300).map(|i| format!("10.{}.{}.0/24", i * 7 % 256, i * 31 % 256));
    let nested = ["10.4.0.0/14", "10.4.0.0/16", "10.5.0.0/16", "10.5.6.0/23", "10.5.6.0/24", "10.5.7.128/25"];
    let few = ["172.16.0.0/13", "172.16.4.0/22", "169.254.7.0/24", "100.64.0.0/11", "100.64.9.0/24"];
    let six = [
        "fd12:3456:789a::/48",
        "fd12:3456:789a:1::/64",
        "2001:db8:1::/48",
        "2001:db8:8000::/33",
        "2001:db8:9:3::/64",
    ];
    let public = (1..90).map(|i| format!("{}.0.113.0/24", if i == 10 { 200 } else { i }));
    let some = |list: &[&str]| crowded(list.iter().map(|r| (*r).to_owned()));
    for doc in [crowded(spread(60)), crowded(wide), some(&nested), some(&few), some(&six), crowded(public)] {
        let original = Original::of(&doc);
        for _ in 0..DRAWS / 2 {
            let copy = redact(&doc, all_of_it());
            let found = original.found_in(&copy.document);
            assert!(found.is_empty(), "{found:#?}");
            hangs_together(&doc, &copy);
        }
    }
}

/// Then there is nothing else to draw, and leaving it out is better than the real one.
#[test]
fn an_address_without_another_to_become_is_left_out_and_counted() {
    let doc = crowded((0..256).map(|i| format!("192.168.{i}.0/24")));
    let original = Original::of(&doc);
    for _ in 0..5 {
        let copy = redact(&doc, all_of_it());
        assert_eq!(original.found_in(&copy.document), Vec::<String>::new());
        assert_eq!((copy.document.devices.len(), copy.document.subnets.len()), (256, 0));
        assert!(copy.dropped.addresses >= 256, "{:?}", copy.dropped);
    }
}

#[test]
fn a_new_name_is_never_one_that_somebody_gave() {
    let mut doc = Document::new("Network design");
    let layer = doc.layers.at(0).unwrap().id.clone();
    for name in ["Router 1", "router 3", "Main"] {
        doc.devices
            .insert(Device { name: name.into(), ..Device::new(DeviceType::Router, 0., 0., layer.clone()) });
    }
    doc.racks.insert(Rack::new("Rack 1", 42));
    let copy = redact(&doc, all_of_it()).document;
    let new: Vec<&str> = copy.devices.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(new, ["Router 2", "Router 4", "Router 5"]);
    assert_eq!(
        (copy.racks.at(0).unwrap().name.as_str(), copy.project.name.as_str()),
        ("Rack 2", "Safe copy")
    );
}

/// The most telling things that somebody could write into any field.
#[test]
fn what_somebody_writes_into_any_field_goes() {
    const TELLING: &[&str] = &[
        "Harbour House",
        "SN-4711-0815",
        "10.20.30.4",
        "10.20.30.0/24",
        "wan 198.51.100.7/29",
        "at 10.20.30.4, port 443",
        "10.20.30.4:443",
        "239.20.30.4",
        "240.1.2.3",
        "127.20.30.4",
        "fe80::4711",
        "fe80::21a:2bff:fe3c:4d5e",
        "fd12:3456:789a::1",
        "2001:db8:4711::1",
        "00:11:22:33:44:55",
        "Mac 0011.2233.4455",
        "00-11-22-33-44-55",
        "001122334455",
        "0201 555 0123",
        "+44 20 7946 0018",
        "0201/5550123",
        "5550123",
        "2026-12-24",
        "https://intranet.example.net/x",
        "it@example.net",
        "123456789.123",
        "#12345",
    ];
    fn write(value: &mut Value, path: &[&str], text: &str) {
        match (value, path) {
            (Value::Array(items), _) => items.iter_mut().for_each(|v| write(v, path, text)),
            (Value::Object(map), [key, rest @ ..]) => {
                if let Some(v) = map.get_mut(*key) {
                    write(v, rest, text);
                }
            }
            (Value::String(s), []) => *s = text.to_owned(),
            _ => {}
        }
    }
    // A few devices are enough, and quicker.
    let mut doc = maximal::maximal("Quarry");
    let more: Vec<Id> = doc.devices.ids().skip(4).cloned().collect();
    more.iter().for_each(|id| drop(doc.devices.remove(id.as_str())));
    let more: Vec<Id> = doc.links.ids().skip(2).cloned().collect();
    more.iter().for_each(|id| drop(doc.links.remove(id.as_str())));
    let full = serde_json::to_value(doc).unwrap();
    let mut all = Vec::new();
    strings(&full, "", &mut all);
    let paths: BTreeSet<&str> = all.iter().map(|(path, _)| path.as_str()).collect();
    assert!(paths.len() > 150, "{}", paths.len());
    // Ids and the words that say what kind of thing something is decide what is there at all, so each
    // of them has its turn by itself. All others are written at once.
    let decides = |path: &&&str| {
        let field = path.rsplit('.').next().unwrap();
        field == "id"
            || field.ends_with("Id")
            || ["kind", "type", "throughTo", "hiddenLayers"].contains(&field)
    };
    let single: Vec<Vec<&str>> = paths.iter().filter(decides).map(|path| vec![*path]).collect();
    let others: Vec<&str> = paths.iter().filter(|path| !decides(path)).copied().collect();
    let tries = TELLING.iter().map(|text| (&others, text));
    for (paths, text) in tries.chain(single.iter().flat_map(|own| TELLING[..3].iter().map(move |t| (own, t))))
    {
        let mut value = full.clone();
        for path in paths {
            write(&mut value, &path.split('.').skip(1).collect::<Vec<_>>(), text);
        }
        // Not every text can be a kind of object.
        let Ok(doc) = serde_json::from_value::<Document>(value) else {
            assert!(paths.len() == 1);
            continue;
        };
        let copy = redact(&doc, all_of_it()).document;
        assert!(paths.len() == 1 || copy.devices.len() == 4);
        let copy = serde_json::to_value(copy).unwrap();
        let mut all = Vec::new();
        strings(&copy, "", &mut all);
        let kept: Vec<_> = all.iter().filter(|(_, own)| names(own, text)).collect();
        assert!(kept.is_empty(), "{text}: {kept:?}");
    }
}
