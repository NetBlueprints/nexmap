//! Colour by VLAN, subnet, site, location, status or vendor: which devices and
//! links belong together, and how each group is drawn.
//!
//! It reads what the design records and guesses nothing, so a device with no
//! evidence is in no group, and one in several groups is in all of them.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    net::IpAddr,
    sync::Arc,
};

use nexmap_engine::{
    fit::{cable::Family, link_kind},
    graph::Graph,
    ip::{Cidr, CidrIndex, parse_host, to_int},
    port_vlan::PortVlans,
};
use nexmap_model::{
    Device, Document, Id, Lifecycle, Link, LinkMode, Location, PortRef, Rack, RackCable, Subnet,
};

use crate::{
    places::Located,
    text::{clip, natural_cmp},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColourBy {
    Vlan,
    Subnet,
    Site,
    Location,
    Status,
    Vendor,
    /// Links only: what kind of cable each is.
    Cable,
}

impl ColourBy {
    pub const ALL: [Self; 7] =
        [Self::Vlan, Self::Subnet, Self::Site, Self::Location, Self::Status, Self::Vendor, Self::Cable];

    pub fn label(self) -> &'static str {
        match self {
            Self::Vlan => "VLAN",
            Self::Subnet => "Subnet",
            Self::Site => "Site",
            Self::Location => "Location",
            Self::Status => "Status",
            Self::Vendor => "Vendor",
            Self::Cable => "Cable",
        }
    }

    /// The legend line for devices in no group.
    pub fn none_label(self) -> &'static str {
        match self {
            Self::Vlan => "No VLAN recorded",
            Self::Subnet => "Not in a subnet",
            Self::Site => "No site",
            Self::Location => "No location",
            Self::Status => "Not set",
            Self::Vendor => "No vendor",
            Self::Cable => "No cable",
        }
    }

    /// What to do when the view has no groups at all.
    pub fn empty_hint(self) -> &'static str {
        match self {
            Self::Vlan => "Set VLANs on ports, links or subnets to see them here.",
            Self::Subnet => "Add subnets in IP Plan and give devices an address to see them here.",
            Self::Site | Self::Location => "Place devices or their racks in Locations to see them here.",
            Self::Status => "Give devices a status to see it here.",
            Self::Vendor => "Fill in Vendor on your devices to see them here.",
            Self::Cable => "Give links the ports they join, or a type such as fibre, to see them here.",
        }
    }
}

/// Six hues that stay apart for the common kinds of colour blindness, any two side
/// by side, stepped for light and dark backgrounds.
pub const LIGHT_COLOURS: [&str; 6] = ["#2a6fd6", "#dd9000", "#00916a", "#c03a1e", "#3ea6e0", "#c86fa6"];
pub const DARK_COLOURS: [&str; 6] = ["#2b78c8", "#e8a81c", "#12a27a", "#d4521a", "#74c0f0", "#cf7fb4"];

/// Past six groups the hues come round again with another line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LinePattern {
    Solid,
    Dashed,
    Dotted,
}

/// How a group is drawn. The line tells apart groups that share a hue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GroupStyle {
    /// A position in [`LIGHT_COLOURS`] and [`DARK_COLOURS`].
    pub hue: usize,
    pub line: LinePattern,
    /// The colour somebody gave it, in place of the hue.
    pub own: Option<[u8; 3]>,
}

/// One line of the legend.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    /// Stays the same from one view to the next, such as `vlan:20`.
    pub key: String,
    pub label: String,
    /// A second name for the same thing: a VLAN's name, or a location's path.
    pub detail: Option<String>,
    pub style: GroupStyle,
    pub devices: usize,
    pub links: usize,
}

/// One group as marked on a device or link. The text is there so that a group
/// never depends on its colour alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub key: String,
    pub style: GroupStyle,
    pub text: String,
}

/// The groups one device or link is in. Everything in the same groups shares one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    pub marks: Vec<Mark>,
    /// All of them in words, for tooltips and screen readers.
    pub names: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColourView {
    pub by: ColourBy,
    /// In legend order.
    pub groups: Vec<Group>,
    /// Only devices in at least one group are here, and the same goes for links.
    pub devices: HashMap<Id, Arc<Tag>>,
    pub links: HashMap<Id, Arc<Tag>>,
    pub ungrouped_devices: usize,
    /// Devices in more than one group, which is why counts can add up to more than
    /// the total.
    pub multi_devices: usize,
}

/// A group as first found, before it has a style.
#[derive(Clone, Debug, Default)]
struct Found {
    key: String,
    label: String,
    detail: Option<String>,
    /// Written on the canvas, instead of the label, when space is shared.
    short: Option<String>,
    /// Place in the legend; ties go by label.
    order: u128,
    hue: Option<usize>,
    /// The colour somebody gave it.
    own: Option<[u8; 3]>,
}

/// Groups by position, so membership is a list of small numbers.
#[derive(Default)]
struct Groups {
    found: Vec<Found>,
    index: HashMap<String, usize>,
}

impl Groups {
    fn add(&mut self, group: Found) -> usize {
        *self.index.entry(group.key.clone()).or_insert_with(|| {
            self.found.push(group);
            self.found.len() - 1
        })
    }
}

/// Group numbers for every device and link, in document order.
struct Members {
    groups: Groups,
    devices: Vec<Vec<usize>>,
    links: Vec<Vec<usize>>,
}

/// Works out a view. Pass the previous one so groups that are still there keep
/// their colours.
pub fn colour_view(doc: &Document, by: ColourBy, previous: Option<&ColourView>) -> ColourView {
    let members = match by {
        ColourBy::Vlan => by_vlan(doc),
        ColourBy::Subnet => by_subnet(doc),
        ColourBy::Site | ColourBy::Location => by_place(doc, by == ColourBy::Site),
        ColourBy::Status => by_device(doc, |d| status_group(d.status.as_ref()).into_iter().collect()),
        ColourBy::Cable => by_cable(doc),
        ColourBy::Vendor => by_device(doc, |d| {
            let vendor = d.vendor.as_deref().unwrap_or_default().trim();
            (!vendor.is_empty())
                .then(|| Found {
                    key: format!("vendor:{}", vendor.to_lowercase()),
                    label: vendor.to_owned(),
                    ..Found::default()
                })
                .into_iter()
                .collect()
        }),
    };
    let found = &members.groups.found;
    let mut keep: HashMap<&str, GroupStyle> = previous
        .filter(|p| p.by == by)
        .into_iter()
        .flat_map(|p| p.groups.iter().map(|g| (g.key.as_str(), g.style)))
        .collect();
    keep.extend(found.iter().filter_map(|f| {
        Some((f.key.as_str(), GroupStyle { hue: f.hue?, line: LinePattern::Solid, own: None }))
    }));
    let mut styles = assign_styles(&found.iter().map(|f| f.key.as_str()).collect::<Vec<_>>(), &keep);
    let mut owned: HashMap<[u8; 3], usize> = HashMap::new();
    found.iter().filter_map(|f| f.own).for_each(|own| *owned.entry(own).or_default() += 1);
    for (style, f) in styles.iter_mut().zip(found) {
        style.own = f.own;
        // With a colour nobody else has it needs no line of its own.
        if f.own.is_some_and(|own| owned.get(&own) == Some(&1)) {
            style.line = LinePattern::Solid;
        }
    }

    let mut tags: HashMap<Vec<usize>, Arc<Tag>> = HashMap::new();
    let mut tag = |groups: &Vec<usize>| {
        let make = || Arc::new(make_tag(groups, found, &styles, by));
        Arc::clone(tags.entry(groups.clone()).or_insert_with(make))
    };
    let mut device_counts = vec![0; found.len()];
    let mut link_counts = vec![0; found.len()];
    let mut mark_all = |ids: Vec<&Id>, members: &[Vec<usize>], counts: &mut [usize]| {
        let mut out = HashMap::new();
        for (id, groups) in ids.into_iter().zip(members).filter(|(_, groups)| !groups.is_empty()) {
            groups.iter().for_each(|&g| counts[g] += 1);
            out.insert(id.clone(), tag(groups));
        }
        out
    };
    let devices = mark_all(doc.devices.ids().collect(), &members.devices, &mut device_counts);
    let links = mark_all(doc.links.ids().collect(), &members.links, &mut link_counts);

    let mut order: Vec<usize> = (0..found.len()).collect();
    order.sort_by(|&a, &b| {
        let (a, b) = (&found[a], &found[b]);
        a.order.cmp(&b.order).then_with(|| natural_cmp(&a.label, &b.label)).then_with(|| a.key.cmp(&b.key))
    });
    let groups = order
        .into_iter()
        .map(|i| Group {
            key: found[i].key.clone(),
            label: found[i].label.clone(),
            detail: found[i].detail.clone(),
            style: styles[i],
            devices: device_counts[i],
            links: link_counts[i],
        })
        .collect();
    ColourView {
        by,
        groups,
        // A cable is no matter of a device, so none is missing one.
        ungrouped_devices: if by == ColourBy::Cable { 0 } else { doc.devices.len() - devices.len() },
        multi_devices: members.devices.iter().filter(|g| g.len() > 1).count(),
        devices,
        links,
    }
}

fn make_tag(groups: &[usize], found: &[Found], styles: &[GroupStyle], by: ColourBy) -> Tag {
    let marks = groups
        .iter()
        .map(|&g| {
            let f = &found[g];
            let text = match groups.len() {
                1 => clip(&f.label, 18),
                _ => clip(f.short.as_deref().unwrap_or(&f.label), 14),
            };
            Mark { key: f.key.clone(), style: styles[g], text }
        })
        .collect();
    let names: Vec<String> = groups
        .iter()
        .map(|&g| match &found[g] {
            Found { label, detail: Some(detail), .. } if by != ColourBy::Location => {
                format!("{label} {detail}")
            }
            f => f.label.clone(),
        })
        .collect();
    Tag { marks, names: names.join(", ") }
}

/// Gives each group a style. Its key picks a preferred hue, so removing one group
/// leaves the others alone; a taken hue moves on to the next free one, and once all
/// are used the next line starts.
fn assign_styles(keys: &[&str], keep: &HashMap<&str, GroupStyle>) -> Vec<GroupStyle> {
    const LINES: [LinePattern; 3] = [LinePattern::Solid, LinePattern::Dashed, LinePattern::Dotted];
    const HUES: usize = LIGHT_COLOURS.len();
    let slot = |style: GroupStyle| style.line as usize * HUES + style.hue % HUES;
    let mut used = [0usize; HUES * 3];
    for key in keys {
        if let Some(&style) = keep.get(key) {
            used[slot(style)] += 1;
        }
    }
    keys.iter()
        .map(|key| {
            if let Some(&style) = keep.get(key) {
                return style;
            }
            let least = used.iter().copied().min().unwrap_or(0);
            let start = hash(key) as usize % HUES;
            let mut all = LINES.into_iter().flat_map(|line| {
                (0..HUES).map(move |i| GroupStyle { hue: (start + i) % HUES, line, own: None })
            });
            let first = GroupStyle { hue: start, line: LinePattern::Solid, own: None };
            let style = all.find(|s| used[slot(*s)] == least).unwrap_or(first);
            used[slot(style)] += 1;
            style
        })
        .collect()
}

/// `#rgb` or `#rrggbb`, as a colour in a file is written.
fn read_colour(text: &str) -> Option<[u8; 3]> {
    let hex = text.trim().strip_prefix('#')?;
    let value = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        3 => Some([8, 4, 0].map(|shift| (value >> shift & 15) as u8 * 17)),
        6 => Some([16, 8, 0].map(|shift| (value >> shift & 255) as u8)),
        _ => None,
    }
}

/// The hue or the colour of a VLAN, as every list and drawing shows it: its own, or a hue by
/// where it comes in the list of VLANs.
pub fn vlan_colour(doc: &Document, vlan: u16) -> (usize, Option<[u8; 3]>) {
    let found = doc.vlans.iter().position(|v| v.vlan_id == i64::from(vlan));
    let own = found.and_then(|i| read_colour(doc.vlans.at(i)?.color.as_deref()?));
    (found.unwrap_or(usize::from(vlan)) % LIGHT_COLOURS.len(), own)
}

/// Which of the hues is most like a colour in a file. None for a grey, which is like none.
fn nearest_hue(colour: &str) -> Option<usize> {
    let read = |hex: &str| Some(read_colour(hex)?.map(f64::from));
    let own = read(colour)?;
    let (most, least) = own.iter().fold((0f64, 255f64), |(m, l), c| (m.max(*c), l.min(*c)));
    if most - least < 24. {
        return None;
    }
    let apart = |hex: &str| {
        read(hex).map_or(f64::INFINITY, |c| c.iter().zip(own).map(|(a, b)| (a - b).powi(2)).sum())
    };
    (0..LIGHT_COLOURS.len()).min_by(|a, b| apart(LIGHT_COLOURS[*a]).total_cmp(&apart(LIGHT_COLOURS[*b])))
}

/// FNV-1a over UTF-16, as the web version hashes, so a design keeps its colours.
fn hash(text: &str) -> u32 {
    text.encode_utf16().fold(2_166_136_261, |h, c| (h ^ u32::from(c)).wrapping_mul(16_777_619))
}

/// Groups found per device. A link is in a group when both its ends are.
fn by_device(doc: &Document, groups_of: impl Fn(&Device) -> Vec<Found>) -> Members {
    let mut groups = Groups::default();
    let devices: Vec<Vec<usize>> =
        doc.devices.iter().map(|d| groups_of(d).into_iter().map(|f| groups.add(f)).collect()).collect();
    let of = |id: &Id| doc.devices.position(id.as_str()).map(|i| devices[i].as_slice()).unwrap_or_default();
    let shared = |l: &Link| {
        let far = of(&l.target_id);
        of(&l.source_id).iter().copied().filter(|g| far.contains(g)).collect()
    };
    let links = doc.links.iter().map(shared).collect();
    Members { groups, devices, links }
}

/// Links by the kind of cable they are. Where nothing tells, a link is in no group.
fn by_cable(doc: &Document) -> Members {
    let key = |a: &PortRef, b: &PortRef| {
        let end = |p: &PortRef| (p.device_id.clone(), p.iface_id.clone());
        let (a, b) = (end(a), end(b));
        if a < b { (a, b) } else { (b, a) }
    };
    let cables: HashMap<_, &RackCable> =
        doc.rack_cables.iter().map(|c| (key(&c.a_end, &c.b_end), c)).collect();
    let mut groups = Groups::default();
    let links = doc.links.iter().map(|link| {
        let cable = link.source_iface_id.as_ref().zip(link.target_iface_id.as_ref()).and_then(|(a, b)| {
            let end = |device: &Id, port: &Id| PortRef { device_id: device.clone(), iface_id: port.clone() };
            cables.get(&key(&end(&link.source_id, a), &end(&link.target_id, b))).copied()
        });
        let family = Family::of(link_kind(doc, link, cable).as_ref());
        if family == Family::Unknown {
            return Vec::new();
        }
        let place = Family::ALL.iter().position(|f| *f == family).unwrap_or_default();
        vec![groups.add(Found {
            key: format!("cable:{}", family.key()),
            label: family.label().into(),
            order: place as u128,
            // The common kinds always look the same: copper blue, fibre amber, and so on.
            hue: (place < LIGHT_COLOURS.len()).then_some(place),
            own: None,
            ..Found::default()
        })]
    });
    let links = links.collect();
    Members { groups, devices: vec![Vec::new(); doc.devices.len()], links }
}

fn status_group(status: Option<&Lifecycle>) -> Option<Found> {
    // A fixed colour each, so amber always means maintenance.
    let (order, hue, status) = match status {
        Some(Lifecycle::Planned) => (0, 0, "Planned"),
        Some(Lifecycle::Maintenance) => (2, 1, "Maintenance"),
        Some(Lifecycle::Decommissioned) => (3, 3, "Decommissioned"),
        // A word from a newer version is not a fact to state, and nor is what nobody has said.
        None | Some(Lifecycle::Other(_)) => return None,
        Some(Lifecycle::Active) => (1, 2, "Active"),
    };
    Some(Found {
        key: format!("status:{}", status.to_lowercase()),
        label: status.into(),
        order,
        hue: Some(hue),
        own: None,
        ..Found::default()
    })
}

/// The most specific subnet for every address a device has, each once.
fn subnets_of<'a>(index: &CidrIndex<&'a Subnet>, device: &Device) -> Vec<(Cidr, &'a Subnet)> {
    let ports = device.interfaces.iter().filter_map(|p| p.ip.as_deref());
    let addresses = device.management_ip.as_deref().into_iter().chain(ports).filter_map(parse_host);
    let mut out: Vec<(Cidr, &Subnet)> = Vec::new();
    for (cidr, subnet) in addresses.filter_map(|ip: IpAddr| index.best(ip)) {
        if !out.iter().any(|(_, s)| s.id == subnet.id) {
            out.push((cidr, *subnet));
        }
    }
    out
}

fn subnet_index(doc: &Document) -> CidrIndex<&Subnet> {
    doc.subnets.iter().filter_map(|s| Some((Cidr::parse(&s.cidr)?, s))).collect()
}

fn by_subnet(doc: &Document) -> Members {
    let index = subnet_index(doc);
    by_device(doc, |d| {
        subnets_of(&index, d)
            .into_iter()
            .map(|(cidr, s)| Found {
                key: format!("subnet:{}", s.id),
                label: s.cidr.trim().to_owned(),
                detail: filled(s.name.as_deref()),
                order: to_int(cidr.network()),
                ..Found::default()
            })
            .collect()
    })
}

fn filled(text: Option<&str>) -> Option<String> {
    text.map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned)
}

fn is_vlan(v: i64) -> bool {
    (1..=4094).contains(&v)
}

/// More of a list of VLANs is not read.
pub(crate) const MOST_OF_A_LIST: usize = 500;

/// "10 – 12", "10 to 12" and "10..12" as "10-12", in lower case. All else stays as it is.
pub(crate) fn with_plain_ranges(text: &str) -> String {
    const WORDS: [&str; 8] = ["to", "through", "thru", "until", "bis", "t/m", "..", "..."];
    let text = text.trim().to_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut left = text.as_str();
    while let Some(c) = left.chars().next() {
        let gap = left.len() - left.trim_start_matches(|c: char| !c.is_ascii_digit()).len();
        let between = &left[..gap];
        let word = between.trim();
        let is_dash = matches!(word, "-" | "–" | "—" | "−" | "‐" | "‑");
        let after_number = out.ends_with(|c: char| c.is_ascii_digit());
        if after_number && gap < left.len() && (is_dash || WORDS.contains(&word)) {
            out.push('-');
            left = &left[gap..];
            continue;
        }
        out.push(if matches!(c, '–' | '—' | '−' | '‐' | '‑') { '-' } else { c });
        left = &left[c.len_utf8()..];
    }
    // A dash that leads nowhere stays with its number, as nobody knows what it stands for.
    while let Some(gap) = out.find(" -").or_else(|| out.find("- ").map(|i| i + 1)) {
        out.remove(gap);
    }
    out
}

/// VLAN numbers in free text such as "10, 20, 30-32". A wide range such as
/// "1-4094" is a policy, not a list, so it counts only VLANs in `known`.
pub fn parse_vlan_list(text: &str, known: &BTreeSet<u16>) -> BTreeSet<u16> {
    const WIDE: u16 = 16;
    let mut out = BTreeSet::new();
    let text: String = text.chars().take(MOST_OF_A_LIST).collect();
    for part in with_plain_ranges(&text).split(|c: char| matches!(c, ',' | ';' | '/') || c.is_whitespace()) {
        let part = part.strip_prefix("vlans").or_else(|| part.strip_prefix("vlan")).unwrap_or(part);
        let (from, to) = part.split_once('-').unwrap_or((part, part));
        let number = |t: &str| {
            let digits = (1..=4).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit());
            t.parse::<u16>().ok().filter(|v| digits && is_vlan(i64::from(*v)))
        };
        let (Some(from), Some(to)) = (number(from), number(to)) else { continue };
        if to < from {
            continue;
        }
        if to - from < WIDE {
            out.extend(from..=to);
        } else {
            out.extend(known.range(from..=to));
        }
    }
    out
}

fn by_vlan(doc: &Document) -> Members {
    let known: BTreeSet<u16> =
        doc.vlans.iter().filter(|v| is_vlan(v.vlan_id)).map(|v| v.vlan_id as u16).collect();
    let graph = Graph::new(doc);
    let evidence = PortVlans::new(doc, &graph);
    let index = subnet_index(doc);
    let listed: Vec<BTreeSet<u16>> = doc
        .links
        .iter()
        .map(|l| {
            let texts = [l.vlan.as_deref(), l.native_vlan.as_deref()];
            texts.into_iter().flatten().flat_map(|t| parse_vlan_list(t, &known)).collect()
        })
        .collect();

    let mut devices: Vec<BTreeSet<u16>> = doc
        .devices
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let own = d.interfaces.iter().filter_map(|p| p.vlan);
            let subnets = subnets_of(&index, d);
            let addressed = subnets.iter().filter_map(|(_, s)| u16::try_from(s.vlan_id?).ok());
            let patched = evidence.of(i).into_iter().map(|p| p.vlan);
            own.chain(addressed).chain(patched).filter(|v| is_vlan(i64::from(*v))).collect()
        })
        .collect();
    for (l, vlans) in doc.links.iter().zip(&listed).filter(|(_, vlans)| !vlans.is_empty()) {
        for end in [&l.source_id, &l.target_id] {
            if let Some(i) = graph.position(end.as_str()) {
                devices[i].extend(vlans);
            }
        }
    }

    // A link records its own VLANs, and that wins over what its ends share.
    let links: Vec<BTreeSet<u16>> = doc
        .links
        .iter()
        .zip(listed)
        .map(|(l, mut vlans)| {
            if l.mode == Some(LinkMode::Trunk) {
                return vlans;
            }
            for (device, port) in [(&l.source_id, &l.source_iface_id), (&l.target_id, &l.target_iface_id)] {
                let device = doc.devices.get(device.as_str());
                let port = device.zip(port.as_ref()).and_then(|(d, p)| d.interface(p.as_str()));
                vlans.extend(port.and_then(|p| p.vlan).filter(|v| is_vlan(i64::from(*v))));
            }
            // Otherwise only a plain link to something in exactly one VLAN is clear.
            let ends = [&l.source_id, &l.target_id].map(|id| graph.position(id.as_str()));
            if let (true, [Some(a), Some(b)]) = (vlans.is_empty(), ends) {
                let (one, other) = if devices[a].len() == 1 { (a, b) } else { (b, a) };
                if devices[one].len() == 1 && devices[one].is_subset(&devices[other]) {
                    vlans.clone_from(&devices[one]);
                }
            }
            vlans
        })
        .collect();

    let names: HashMap<i64, &str> = doc.vlans.iter().rev().map(|v| (v.vlan_id, v.name.as_str())).collect();
    let mut groups = Groups::default();
    let mut number = |sets: Vec<BTreeSet<u16>>| -> Vec<Vec<usize>> {
        let mut group = |v: u16| {
            groups.add(Found {
                key: format!("vlan:{v}"),
                label: format!("VLAN {v}"),
                detail: filled(names.get(&i64::from(v)).copied()),
                short: Some(v.to_string()),
                order: v.into(),
                hue: known.contains(&v).then(|| vlan_colour(doc, v).0).filter(|_| known.len() <= 6),
                own: vlan_colour(doc, v).1,
            })
        };
        sets.into_iter().map(|set| set.into_iter().map(&mut group).collect()).collect()
    };
    let (devices, links) = (number(devices), number(links));
    Members { groups, devices, links }
}

/// Site is the top of the location tree, location the exact place. A device's own
/// place counts first, then its rack's, then the older free-text labels.
fn by_place(doc: &Document, top: bool) -> Members {
    // A free-text label joins the tree's group of the same name if there is only one.
    let mut by_name: HashMap<String, Option<&Location>> = HashMap::new();
    for l in doc.locations.iter() {
        let is_root = l.parent_id.as_ref().is_none_or(|p| !doc.locations.contains(p.as_str()));
        if !top || is_root {
            by_name.entry(l.name.trim().to_lowercase()).and_modify(|n| *n = None).or_insert(Some(l));
        }
    }
    let of_node = |l: &Location| {
        let path = location_path(doc, &l.id);
        let label = filled(Some(&l.name)).unwrap_or_else(|| "Unnamed".into());
        Found {
            key: format!("loc:{}", l.id),
            detail: Some(path).filter(|p| *p != label),
            label,
            // A place with a colour of its own keeps it, as near as these come to it.
            hue: l.color.as_deref().and_then(nearest_hue),
            own: None,
            ..Found::default()
        }
    };
    let of_text = |text: Option<&str>| {
        let label = filled(text)?;
        let key = label.to_lowercase();
        Some(match by_name.get(&key) {
            Some(Some(node)) => of_node(node),
            _ => Found { key: format!("text:{key}"), label, ..Found::default() },
        })
    };
    let of_id = |id: Option<&Id>| {
        let chain = location_chain(doc, id?);
        (if top { chain.first() } else { chain.last() }).map(|l| of_node(l))
    };
    // Where it stands on a floor plan goes before what was set for it, as everywhere.
    let located = Located::of(doc);
    by_device(doc, |d| {
        let rack: Option<&Rack> = d.rack_id.as_ref().and_then(|id| doc.racks.get(id.as_str()));
        of_id(located.at(&d.id))
            .or_else(|| of_id(d.location_id.as_ref()))
            .or_else(|| of_id(rack?.location_id.as_ref()))
            .or_else(|| of_text(d.location.as_deref()))
            .or_else(|| of_text(rack?.site.as_deref()))
            .into_iter()
            .collect()
    })
}

/// A place and everything it is in, outermost first. A loop in a damaged file ends
/// the chain instead of hanging.
pub fn location_chain<'a>(doc: &'a Document, id: &Id) -> Vec<&'a Location> {
    let mut chain: Vec<&Location> = Vec::new();
    let mut seen = HashSet::new();
    let mut next = doc.locations.get(id.as_str());
    while let Some(l) = next.filter(|l| seen.insert(&l.id)) {
        chain.push(l);
        next = l.parent_id.as_ref().and_then(|p| doc.locations.get(p.as_str()));
    }
    chain.reverse();
    chain
}

/// A place in full, such as "HQ/Floor 1/Room 4", using short codes where set.
/// Of one deeper than anything real, only the innermost places are named.
pub(crate) fn location_path(doc: &Document, id: &Id) -> String {
    const DEEPEST: usize = 32;
    let mut parts: Vec<&str> = Vec::new();
    let mut seen = HashSet::new();
    let mut next = doc.locations.get(id.as_str());
    while let Some(l) = next.filter(|l| seen.insert(&l.id)) {
        if parts.len() == DEEPEST {
            parts.push("…");
            break;
        }
        parts.push(l.code.as_deref().map(str::trim).filter(|c| !c.is_empty()).unwrap_or(l.name.trim()));
        next = l.parent_id.as_ref().and_then(|p| doc.locations.get(p.as_str()));
    }
    parts.reverse();
    parts.join("/")
}

/// The devices and links in any of `keys`, for picking groups out in the legend.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Matches {
    pub devices: HashSet<Id>,
    pub links: HashSet<Id>,
}

impl ColourView {
    /// What to keep bright when these legend lines are picked. `ungrouped` picks
    /// the line for things in no group.
    pub fn members(&self, doc: &Document, keys: &HashSet<String>, ungrouped: bool) -> Matches {
        let pick = |tags: &HashMap<Id, Arc<Tag>>, id: &Id| match tags.get(id) {
            Some(tag) => tag.marks.iter().any(|m| keys.contains(&m.key)),
            None => ungrouped,
        };
        Matches {
            devices: doc.devices.ids().filter(|id| pick(&self.devices, id)).cloned().collect(),
            links: doc.links.ids().filter(|id| pick(&self.links, id)).cloned().collect(),
        }
    }

    /// The same view cut down to part of the design, with its counts, for exports.
    pub fn scoped(&self, devices: &HashSet<Id>, links: &HashSet<Id>) -> Self {
        let cut = |ids: &HashSet<Id>, tags: &HashMap<Id, Arc<Tag>>| -> HashMap<Id, Arc<Tag>> {
            ids.iter().filter_map(|id| Some((id.clone(), Arc::clone(tags.get(id)?)))).collect()
        };
        let count = |tags: &HashMap<Id, Arc<Tag>>, key: &str| {
            tags.values().filter(|t| t.marks.iter().any(|m| m.key == key)).count()
        };
        let ungrouped_devices = devices.iter().filter(|id| !self.devices.contains_key(*id)).count();
        let (devices, links) = (cut(devices, &self.devices), cut(links, &self.links));
        let groups = self.groups.iter().map(|g| Group {
            devices: count(&devices, &g.key),
            links: count(&links, &g.key),
            ..g.clone()
        });
        Self {
            by: self.by,
            groups: groups.filter(|g| g.devices + g.links > 0).collect(),
            ungrouped_devices,
            multi_devices: devices.values().filter(|t| t.marks.len() > 1).count(),
            devices,
            links,
        }
    }
}

#[cfg(test)]
mod tests {
    use nexmap_model::{LocationKind, Vlan};

    use super::*;
    use crate::testing::*;

    fn view(doc: &Document, by: ColourBy) -> ColourView {
        colour_view(doc, by, None)
    }

    fn device<'a>(v: &'a ColourView, id: &str) -> Option<&'a str> {
        v.devices.get(id).map(|t| t.names.as_str())
    }

    fn link<'a>(v: &'a ColourView, id: &str) -> Option<&'a str> {
        v.links.get(id).map(|t| t.names.as_str())
    }

    fn subnet(doc: &mut Document, cidr: &str, name: Option<&str>, vlan: Option<i64>) {
        let mut s = Subnet::new(cidr);
        s.name = name.map(Into::into);
        s.vlan_id = vlan;
        doc.subnets.insert(s);
    }

    #[test]
    fn vlan_lists_are_read_and_the_rest_ignored() {
        let read = |text: &str, known: &[u16]| {
            parse_vlan_list(text, &known.iter().copied().collect()).into_iter().collect::<Vec<_>>()
        };
        assert_eq!(read("10, 20,30-32", &[]), [10, 20, 30, 31, 32]);
        assert_eq!(read("VLAN20 5 – 6", &[]), [5, 6, 20]);
        for text in [
            "5-7",
            "5 - 7",
            "5- 7",
            "5 -7",
            "5–7",
            "5 — 7",
            "5 to 7",
            "5 bis 7",
            "5..7",
            "VLAN 5 TO 7",
            "5 through 7",
        ] {
            assert_eq!(read(text, &[]), [5, 6, 7], "{text}");
        }
        assert_eq!(read("5 -, 7", &[]), [7], "nobody knows where that leads");
        assert_eq!(read("all, 0, 4095, 30-20, x9, 10-, +5", &[]), [0; 0]);
        assert_eq!(read("1-4094", &[]), [0; 0]);
        assert_eq!(read("1-4094", &[10, 200]), [10, 200]);
    }

    #[test]
    fn links_are_told_apart_by_their_cable() {
        let mut doc = design("switch:a switch:b server:c", "");
        for (id, kinds) in [("a", ["SFP+", "RJ45"]), ("b", ["SFP+", "RJ45"])] {
            doc.devices.update(id, |d| {
                d.interfaces =
                    (0..2).map(|i| port(&format!("{id}{i}"), |p| p.kind = Some(kinds[i].into()))).collect();
            });
        }
        for i in 0..2 {
            join_with(&mut doc, "a", "b", |l| {
                l.id = format!("l{i}").as_str().into();
                l.source_iface_id = Some(format!("a{i}").as_str().into());
                l.target_iface_id = Some(format!("b{i}").as_str().into());
            });
        }
        join_with(&mut doc, "a", "c", |l| l.link_type = Some("Single-mode fibre".into()));
        join_with(&mut doc, "b", "c", |_| {});
        let view = colour_view(&doc, ColourBy::Cable, None);
        let seen: Vec<_> = view.groups.iter().map(|g| (g.label.as_str(), g.links, g.devices)).collect();
        assert_eq!(seen, [("Copper", 1, 0), ("Fibre", 1, 0), ("DAC", 1, 0)]);
        assert_eq!((view.links.len(), view.ungrouped_devices), (3, 0));
        // What is said of the patch cable between the two ports comes first.
        let end = |d: &str, p: &str| PortRef { device_id: d.into(), iface_id: p.into() };
        doc.rack_cables.insert(RackCable {
            kind: Some(nexmap_model::CableKind::Aoc),
            ..RackCable::new(end("b", "b0"), end("a", "a0"), "#000000")
        });
        let view = colour_view(&doc, ColourBy::Cable, None);
        assert!(view.groups.iter().any(|g| g.key == "cable:aoc"), "{:?}", view.groups);
    }

    #[test]
    fn a_devices_vlan_comes_from_its_port_its_subnet_or_nothing() {
        let mut doc = design("switch:sw end-user:pc ip-phone:phone server:lost", "");
        doc.devices.update("sw", |d| d.interfaces = vec![port("p1", |p| p.vlan = Some(10))]);
        doc.devices.update("phone", |d| d.management_ip = Some("10.0.20.5/24".into()));
        join_with(&mut doc, "pc", "sw", |l| l.target_iface_id = Some("p1".into()));
        doc.vlans.insert(Vlan::new(20, "Voice"));
        subnet(&mut doc, "10.0.0.0/8", None, None);
        subnet(&mut doc, "10.0.20.0/24", None, Some(20));
        let v = view(&doc, ColourBy::Vlan);
        assert_eq!(device(&v, "pc"), Some("VLAN 10"));
        assert_eq!(device(&v, "phone"), Some("VLAN 20 Voice"));
        assert_eq!((device(&v, "lost"), v.ungrouped_devices), (None, 1));
        assert_eq!(link(&v, "pc-sw"), Some("VLAN 10"));
    }

    #[test]
    fn both_ends_of_a_trunk_are_in_every_vlan_it_lists() {
        let mut doc = design("switch:a switch:b", "");
        join_with(&mut doc, "a", "b", |l| {
            l.mode = Some(LinkMode::Trunk);
            l.vlan = Some("10,20".into());
        });
        let v = view(&doc, ColourBy::Vlan);
        assert_eq!(device(&v, "a"), Some("VLAN 10, VLAN 20"));
        let marks: Vec<&str> = v.links["a-b"].marks.iter().map(|m| m.text.as_str()).collect();
        assert_eq!((marks, v.multi_devices), (vec!["10", "20"], 2));
        assert!(Arc::ptr_eq(&v.devices["a"], &v.devices["b"]));
    }

    #[test]
    fn what_a_link_carries_is_not_guessed() {
        let mut doc = design("switch:a switch:b end-user:pc", "");
        for id in ["a", "b"] {
            doc.devices.update(id, |d| {
                d.interfaces = [10, 20].map(|v| port(&format!("{v}"), |p| p.vlan = Some(v))).into();
            });
        }
        doc.devices.update("pc", |d| d.management_ip = Some("10.0.20.9".into()));
        subnet(&mut doc, "10.0.20.0/24", None, Some(20));
        join(&mut doc, "a", "b");
        join_with(&mut doc, "b", "a", |l| l.mode = Some(LinkMode::Trunk));
        join(&mut doc, "pc", "a");
        let v = view(&doc, ColourBy::Vlan);
        assert_eq!((link(&v, "a-b"), link(&v, "b-a")), (None, None));
        assert_eq!(link(&v, "pc-a"), Some("VLAN 20"), "the PC is only in 20");
    }

    #[test]
    fn the_most_specific_subnet_wins_and_a_router_is_in_all_of_its_own() {
        let mut doc = design("router:r end-user:pc end-user:bad", "r-pc");
        subnet(&mut doc, "10.0.0.0/8", None, None);
        subnet(&mut doc, "10.0.1.0/24", Some("LAN"), None);
        subnet(&mut doc, "10.0.2.0/24", None, None);
        doc.devices.update("r", |d| {
            d.interfaces = ["10.0.1.1/24", "10.0.2.1"].map(|ip| port(ip, |p| p.ip = Some(ip.into()))).into();
        });
        doc.devices.update("pc", |d| d.management_ip = Some("10.0.1.9".into()));
        doc.devices.update("bad", |d| d.management_ip = Some("not an address".into()));
        let v = view(&doc, ColourBy::Subnet);
        assert_eq!(device(&v, "r"), Some("10.0.1.0/24 LAN, 10.0.2.0/24"));
        assert_eq!((link(&v, "r-pc"), device(&v, "bad")), (Some("10.0.1.0/24 LAN"), None));
    }

    fn located() -> Document {
        let mut doc = design("switch:a switch:b switch:c switch:d switch:e", "");
        for (id, name, kind, parent) in
            [("hq", "HQ", LocationKind::Site, None), ("f1", "Floor 1", LocationKind::Floor, Some("hq"))]
        {
            let mut l = Location::new(name, kind);
            l.id = id.into();
            l.parent_id = parent.map(Into::into);
            doc.locations.insert(l);
        }
        let mut rack = Rack::new("R", 42);
        rack.id = "rk".into();
        rack.location_id = Some("f1".into());
        doc.racks.insert(rack);
        doc.devices.update("a", |d| d.location_id = Some("f1".into()));
        doc.devices.update("b", |d| d.rack_id = Some("rk".into()));
        doc.devices.update("c", |d| d.location = Some("hq".into()));
        doc.devices.update("d", |d| d.location = Some("Annex".into()));
        doc
    }

    #[test]
    fn a_site_is_the_top_of_the_tree_and_a_location_the_exact_place() {
        let doc = located();
        let names =
            |v: &ColourView| ["a", "b", "c", "d", "e"].map(|id| device(v, id).unwrap_or("-").to_owned());
        assert_eq!(names(&view(&doc, ColourBy::Site)), ["HQ", "HQ", "HQ", "Annex", "-"]);
        let place = view(&doc, ColourBy::Location);
        assert_eq!(names(&place), ["Floor 1", "Floor 1", "HQ", "Annex", "-"]);
        let floor = place.groups.iter().find(|g| g.label == "Floor 1").unwrap();
        assert_eq!(floor.detail.as_deref(), Some("HQ/Floor 1"));
    }

    #[test]
    fn what_stands_on_a_plan_has_the_colour_of_where_it_stands() {
        let mut doc = located();
        let plan = nexmap_model::FloorPlan::new(Some("hq".into()), 90., 50.);
        let (of, at) = (plan.id.clone(), nexmap_model::Point { x: 9., y: 9. });
        doc.floor_plans.insert(plan);
        doc.spots.insert(nexmap_model::Spot::new(of, nexmap_model::SpotThing::device("d".into()), at));
        assert_eq!(device(&view(&doc, ColourBy::Location), "d"), Some("HQ"));
    }

    #[test]
    fn a_place_with_a_colour_of_its_own_keeps_it() {
        let mut doc = located();
        let hue = |doc: &Document| {
            view(doc, ColourBy::Location).groups.iter().find(|g| g.label == "Floor 1").unwrap().style.hue
        };
        let usual = hue(&doc);
        for (colour, wanted) in [("#059669", 2), ("#dc2626", 3), ("#2563eb", 0), ("#eab308", 1)] {
            doc.locations.update("f1", |l| l.color = Some(colour.into()));
            assert_eq!(hue(&doc), wanted, "{colour}");
        }
        for colour in ["#777777", "red", ""] {
            doc.locations.update("f1", |l| l.color = Some(colour.into()));
            assert_eq!(hue(&doc), usual, "{colour}");
        }
    }

    #[test]
    fn a_loop_of_locations_does_not_hang() {
        let mut doc = located();
        doc.locations.update("hq", |l| l.parent_id = Some("f1".into()));
        assert!(!view(&doc, ColourBy::Site).groups.is_empty());
    }

    #[test]
    fn a_status_has_a_fixed_colour_and_one_that_nobody_set_has_none() {
        let mut doc = design("switch:a switch:b switch:c switch:d", "");
        doc.devices.update("a", |d| d.status = Some(Lifecycle::Active));
        doc.devices.update("b", |d| d.status = Some(Lifecycle::Planned));
        doc.devices.update("c", |d| d.status = Some("retiring".into()));
        let v = view(&doc, ColourBy::Status);
        let groups: Vec<_> = v.groups.iter().map(|g| (g.label.as_str(), g.style.hue, g.devices)).collect();
        assert_eq!(groups, [("Planned", 0, 1), ("Active", 2, 1)]);
        assert_eq!(v.ungrouped_devices, 2);
    }

    fn vendors(pairs: &[(&str, &str)]) -> Document {
        let mut doc = Document::new("Vendors");
        for (id, vendor) in pairs {
            add_with(&mut doc, "switch".into(), id, |d| d.vendor = Some((*vendor).into()));
        }
        doc
    }

    #[test]
    fn vendors_ignore_case_and_a_link_needs_both_ends() {
        let mut doc = vendors(&[("a", "Acme"), ("b", " acme "), ("c", "Birch"), ("d", " ")]);
        join(&mut doc, "a", "b");
        join(&mut doc, "b", "c");
        let v = view(&doc, ColourBy::Vendor);
        let groups: Vec<_> = v.groups.iter().map(|g| (g.label.as_str(), g.devices, g.links)).collect();
        assert_eq!(groups, [("Acme", 2, 1), ("Birch", 1, 0)]);
        assert_eq!(link(&v, "b-c"), None);

        let picked = v.members(&doc, &["vendor:acme".to_owned()].into(), false);
        assert_eq!((picked.devices, picked.links), (ids("a b"), ids("a-b")));
        assert_eq!(v.members(&doc, &HashSet::new(), true).devices, ids("d"));

        let part = v.scoped(&ids("a d"), &ids(""));
        assert_eq!((part.groups.len(), part.groups[0].devices, part.ungrouped_devices), (1, 1, 1));
    }

    #[test]
    fn eighteen_groups_look_different_and_more_still_work() {
        let keys: Vec<String> = (0..50).map(|i| format!("vlan:{}", i * 10)).collect();
        let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
        let styles = assign_styles(&keys[..18], &HashMap::new());
        assert_eq!(styles.iter().collect::<HashSet<_>>().len(), 18);
        assert!(styles[..6].iter().all(|s| s.line == LinePattern::Solid), "every hue before a new line");
        assert_eq!(assign_styles(&keys, &HashMap::new()).len(), 50);
    }

    #[test]
    fn groups_keep_their_colours_when_others_come_and_go() {
        let one = view(&vendors(&[("1", "B"), ("2", "C"), ("3", "D"), ("4", "E")]), ColourBy::Vendor);
        let changed = vendors(&[("0", "A"), ("2", "C"), ("3", "D"), ("4", "E")]);
        let two = colour_view(&changed, ColourBy::Vendor, Some(&one));
        for g in two.groups.iter().filter(|g| g.label != "A") {
            assert_eq!(one.groups.iter().find(|o| o.key == g.key).unwrap().style, g.style);
        }
    }

    #[test]
    fn a_vlan_keeps_the_colour_somebody_gave_it() {
        let mut doc = design("switch:a", "");
        doc.devices.update("a", |d| {
            d.interfaces = vec![port("p1", |p| p.vlan = Some(10)), port("p2", |p| p.vlan = Some(20))];
        });
        doc.vlans.insert(Vlan { color: Some("#e3b341".into()), ..Vlan::new(10, "Management") });
        doc.vlans.insert(Vlan::new(20, "Home"));
        let v = view(&doc, ColourBy::Vlan);
        let style = |key: &str| v.groups.iter().find(|g| g.key == key).unwrap().style;
        assert_eq!(style("vlan:10").own, Some([0xe3, 0xb3, 0x41]));
        assert_eq!((style("vlan:20").own, style("vlan:20").hue), (None, 1), "its place in the list");
        assert_eq!(vlan_colour(&doc, 10), (0, Some([0xe3, 0xb3, 0x41])));
    }
}
