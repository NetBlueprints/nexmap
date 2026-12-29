//! Complete racks to start from, and whole sites with a rack in each of several areas.

mod sites;

use std::collections::HashMap;

use nexmap_engine::LengthUnit;
use nexmap_model::{Device, Document, Id, Location, LocationKind, PortRef, PowerFeed, RackCable};

use crate::{
    areas,
    cabling::fill_lengths,
    catalogue::{gear, rack_kind},
    gear::{Feed, Names, Side, Width, home_layer, is_pdu, is_rack_ups, needs_power_cord, passes_through},
    placement::{feed_for, next_strip_feed},
    trace::{wire_panel, wired_through},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tier {
    Home,
    Office,
    Enterprise,
}

impl Tier {
    pub const ALL: [Self; 3] = [Self::Home, Self::Office, Self::Enterprise];

    pub fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Office => "Office",
            Self::Enterprise => "Enterprise",
        }
    }
}

/// One unit of a template.
#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub gear: &'static str,
    /// Lowest unit.
    pub ru: i32,
    pub name: &'static str,
    /// Only for a strip or a UPS.
    feed: Option<Feed>,
    channel: Width,
}

#[derive(Debug)]
pub struct Template {
    pub key: &'static str,
    pub tier: Tier,
    pub label: &'static str,
    pub hint: &'static str,
    pub rack: &'static str,
    pub rack_name: &'static str,
    /// Everything with a cord has one on each feed.
    pub dual_corded: bool,
    pub items: &'static [Item],
    /// Where that rack is, when it is part of a site.
    pub area: Option<Spot>,
    /// The other racks of the site.
    pub also: &'static [Stand],
    /// Its cables.
    cords: &'static [Cord],
}

/// A place, from the outside in, with what somebody going there has to know.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub path: &'static [(&'static str, LocationKind)],
    pub note: &'static str,
}

/// One more rack of a site.
#[derive(Debug)]
pub struct Stand {
    pub spot: Spot,
    pub rack: &'static str,
    pub rack_name: &'static str,
    pub items: &'static [Item],
}

/// Cables side by side: from these two ports on, each port to the next. Ports are counted
/// from 1.
#[derive(Debug)]
struct Cord {
    from: (&'static str, usize),
    to: (&'static str, usize),
    count: usize,
    colour: &'static str,
    /// Between the backs of two panels, over this many metres of building.
    metres: Option<f64>,
}

const fn patch(
    from: (&'static str, usize),
    to: (&'static str, usize),
    count: usize,
    colour: &'static str,
) -> Cord {
    Cord { from, to, count, colour, metres: None }
}
const fn tie(
    from: (&'static str, usize),
    to: (&'static str, usize),
    count: usize,
    metres: f64,
    colour: &'static str,
) -> Cord {
    Cord { from, to, count, colour, metres: Some(metres) }
}

const fn at(ru: i32, gear: &'static str, name: &'static str) -> Item {
    Item { gear, ru, name, feed: None, channel: Width::Right }
}
const fn on(feed: Feed, item: Item) -> Item {
    Item { feed: Some(feed), ..item }
}
const fn left(item: Item) -> Item {
    Item { channel: Width::Left, ..item }
}
/// Strips for feeds A and B, in the right and left rear channels.
const STRIP_A: Item = on(Feed::A, at(1, "pdu-full", "pdu-a"));
const STRIP_B: Item = Item { channel: Width::Left, ..on(Feed::B, at(1, "pdu-full", "pdu-b")) };

/// A rack on its own.
macro_rules! alone {
    ($($field:ident: $value:expr),* $(,)?) => {
        Template { $($field: $value,)* area: None, also: &[], cords: &[] }
    };
}

pub static TEMPLATES: [Template; 15] = [
    alone! {
        key: "home-lab-6u",
        tier: Tier::Home,
        label: "Home lab (6U)",
        hint: "Shallow wall cabinet with a switch, router, short server and UPS",
        rack: "wall-6u",
        rack_name: "Home lab",
        dual_corded: false,
        items: &[
            at(6, "patch-24", "patch-01"),
            at(5, "sw-8", "home-sw"),
            at(4, "router", "edge-rtr"),
            at(3, "server-short", "lab-01"),
            at(1, "ups-1u", "ups-01"),
        ],
    },
    Template {
        key: "counter-bracket-5u",
        tier: Tier::Home,
        label: "Behind the counter (5U bracket)",
        hint: "Flat on a wall: a panel, a switch, a firewall and a UPS",
        rack: "bracket-5u",
        rack_name: "Counter",
        dual_corded: false,
        // The heaviest is nearest the wall.
        items: &[
            at(5, "patch-24", "counter-panel"),
            at(4, "sw-24", "counter-sw"),
            at(3, "firewall", "counter-fw"),
            at(1, "ups-1u", "counter-ups"),
        ],
        area: None,
        also: &[],
        cords: &[
            patch(("counter-panel", 1), ("counter-sw", 1), 12, "#2563eb"),
            patch(("counter-fw", 2), ("counter-sw", 24), 1, "#ea580c"),
        ],
    },
    alone! {
        key: "home-media-12u",
        tier: Tier::Home,
        label: "Home media and NAS (12U)",
        hint: "Wall cabinet with a firewall, Wi-Fi controller, NAS and media server",
        rack: "wall-12u",
        rack_name: "Media rack",
        dual_corded: false,
        items: &[
            at(12, "patch-24", "patch-01"),
            at(11, "sw-16", "home-sw"),
            at(10, "router", "router-01"),
            at(9, "firewall", "fw-01"),
            at(8, "wlc", "wifi-01"),
            at(7, "nas-1u", "nas-01"),
            at(6, "server-short", "media-01"),
            at(1, "ups-1u", "ups-01"),
        ],
    },
    alone! {
        key: "office-idf-12u",
        tier: Tier::Office,
        label: "Small office IDF (12U)",
        hint: "Wall cabinet with two access switches, a firewall, Wi-Fi and power strip",
        rack: "wall-12u",
        rack_name: "IDF",
        dual_corded: false,
        items: &[
            at(12, "patch-48", "patch-01"),
            at(11, "sw-48", "access-01"),
            at(10, "sw-48", "access-02"),
            at(9, "cable-mgr", "cm-01"),
            at(8, "router", "router-01"),
            at(7, "firewall", "fw-01"),
            at(6, "wlc", "wifi-01"),
            at(5, "server-short", "srv-01"),
            at(4, "server-short", "srv-02"),
            at(2, "ups-1u", "ups-02"),
            at(1, "ups-1u", "ups-01"),
            on(Feed::A, at(1, "pdu", "pdu-01")),
        ],
    },
    alone! {
        key: "office-server-room-24u",
        tier: Tier::Office,
        label: "Office server room (24U)",
        hint: "Core switch, virtualisation hosts, storage and two UPS units",
        rack: "std-24u-deep",
        rack_name: "Server room",
        dual_corded: false,
        items: &[
            at(24, "patch-48", "patch-01"),
            at(23, "patch-48", "patch-02"),
            at(22, "cable-mgr", "cm-01"),
            at(21, "sw-48", "access-01"),
            at(20, "sw-48", "access-02"),
            at(18, "sw-core", "core-01"),
            at(17, "router", "router-01"),
            at(16, "firewall", "fw-01"),
            at(15, "lb", "lb-01"),
            at(13, "server-2u", "esxi-01"),
            at(11, "server-2u", "esxi-02"),
            at(7, "storage", "san-01"),
            at(3, "ups", "ups-02"),
            at(1, "ups", "ups-01"),
            STRIP_A,
        ],
    },
    alone! {
        key: "ent-core-42u",
        tier: Tier::Enterprise,
        label: "Enterprise core (42U)",
        hint: "Paired core and distribution switches, routers, firewalls and load balancers",
        rack: "std-42u",
        rack_name: "Core",
        dual_corded: true,
        items: &[
            at(42, "patch-48", "patch-01"),
            at(41, "patch-48", "patch-02"),
            at(40, "cable-mgr", "cm-01"),
            at(38, "sw-core", "core-01"),
            at(36, "sw-core", "core-02"),
            at(35, "cable-mgr", "cm-02"),
            at(34, "sw-48", "dist-01"),
            at(33, "sw-48", "dist-02"),
            at(32, "sw-48", "dist-03"),
            at(31, "sw-48", "dist-04"),
            at(30, "cable-mgr", "cm-03"),
            at(29, "router", "router-01"),
            at(28, "router", "router-02"),
            at(27, "firewall", "fw-01"),
            at(26, "firewall", "fw-02"),
            at(25, "lb", "lb-01"),
            at(24, "lb", "lb-02"),
            at(23, "server-1u", "mgmt-01"),
            at(18, "storage", "san-01"),
            on(Feed::B, at(3, "ups", "ups-b")),
            on(Feed::A, at(1, "ups", "ups-a")),
            STRIP_A,
            STRIP_B,
        ],
    },
    alone! {
        key: "ent-compute-42u",
        tier: Tier::Enterprise,
        label: "Enterprise compute (42U)",
        hint: "Top-of-rack switches, a blade chassis, hosts and paired storage",
        rack: "std-42u",
        rack_name: "Compute",
        dual_corded: true,
        items: &[
            at(42, "patch-48", "patch-01"),
            at(41, "sw-48", "tor-01"),
            at(40, "sw-48", "tor-02"),
            at(39, "cable-mgr", "cm-01"),
            at(33, "blade", "blade-01"),
            at(25, "server-2u", "esxi-01"),
            at(23, "server-2u", "esxi-02"),
            at(21, "server-2u", "esxi-03"),
            at(17, "storage", "san-01"),
            at(13, "storage", "san-02"),
            on(Feed::B, at(7, "ups-6u", "ups-b")),
            on(Feed::A, at(1, "ups-6u", "ups-a")),
            STRIP_A,
            STRIP_B,
        ],
    },
    alone! {
        key: "ent-edge-42u",
        tier: Tier::Enterprise,
        label: "Enterprise edge (42U open)",
        hint: "Open rack with border routers, firewalls, fibre and VPN",
        rack: "open-42u",
        rack_name: "Edge",
        dual_corded: false,
        items: &[
            at(41, "patch-48", "patch-01"),
            at(39, "patch-48", "patch-02"),
            at(38, "fibre", "fibre-01"),
            at(37, "cable-mgr", "cm-01"),
            at(36, "router", "border-01"),
            at(35, "router", "border-02"),
            at(34, "firewall", "fw-01"),
            at(33, "firewall", "fw-02"),
            at(31, "sw-core", "core-01"),
            at(30, "lb", "lb-01"),
            at(29, "server-1u", "vpn-01"),
            at(28, "server-1u", "ids-01"),
            at(1, "ups", "ups-a"),
            on(Feed::A, at(1, "pdu-full", "pdu-a")),
        ],
    },
    sites::COMPANY,
    sites::SERVER_ROOM,
    sites::TWO_FLOORS,
    sites::SHOP,
    sites::WORKSHOP,
    sites::SCHOOL,
    sites::TWO_ROOMS,
];

/// Finds a template by its key.
pub fn template(key: &str) -> Option<&'static Template> {
    TEMPLATES.iter().find(|t| t.key == key)
}

impl Template {
    /// How many racks it has.
    pub fn racks(&self) -> usize {
        1 + self.also.len()
    }

    /// Adds its racks, with their gear, areas and cables, at the end of the row. Returns
    /// the id of the first.
    pub fn add_to(&self, document: &mut Document) -> Option<Id> {
        let mut places: Vec<Id> = Vec::new();
        let mut made: HashMap<&str, Id> = HashMap::new();
        let first = self.add_rack(document, self.rack, self.rack_name, self.items, &mut made)?;
        if let Some(spot) = &self.area {
            spot.put(document, &first, &mut places);
        }
        for stand in self.also {
            let id = self.add_rack(document, stand.rack, stand.rack_name, stand.items, &mut made)?;
            stand.spot.put(document, &id, &mut places);
        }
        self.add_cables(document, &made);
        Some(first)
    }

    fn add_rack(
        &self,
        document: &mut Document,
        kind: &str,
        name: &str,
        items: &[Item],
        made: &mut HashMap<&'static str, Id>,
    ) -> Option<Id> {
        let kind = rack_kind(kind)?;
        let mut names = Names::of(document);
        let layer = home_layer(document);
        let last = document
            .racks
            .iter()
            .enumerate()
            .map(|(i, r)| r.order.unwrap_or(i as f64))
            .max_by(f64::total_cmp);
        let mut rack = kind.rack(Names::of_racks(document).free(name));
        rack.order = Some(last.map_or(0., |last| last + 1.));
        let mut added: Vec<Device> = Vec::with_capacity(items.len());
        let on_strip = |feed| items.iter().any(|i| i.feed == Some(feed) && i.gear.starts_with("pdu"));
        let two_feeds = Feed::BOTH.into_iter().all(on_strip);
        let mut turn = 0;
        for item in items {
            let Some(gear) = gear(item.gear) else { continue };
            let slot = gear.slot(item.ru, gear.span_in(kind.height));
            let width = if gear.rail { item.channel } else { Width::Full };
            let mut device = Device {
                rack_id: Some(rack.id.clone()),
                ru: Some(slot.ru),
                ru_span: Some(slot.span),
                side: Some(Side::into(slot.side)),
                bay: Some(width.into()),
                ..gear.device(names.free(item.name), layer.clone())
            };
            let feed = match item.feed {
                Some(feed) => Some(feed.into()),
                None if is_pdu(&device) => Some(feed_for(&device, next_strip_feed(&added))),
                None if self.dual_corded && needs_power_cord(&device) => Some(PowerFeed::Both),
                None if two_feeds && needs_power_cord(&device) => {
                    Some(crate::backs::as_built(&device, &mut turn))
                }
                // Who builds it like this has the gear on its UPS.
                None if is_rack_ups(&device) => Some(PowerFeed::A),
                None => None,
            };
            crate::backs::on_feeds(&mut device, feed);
            if !self.cords.is_empty() && passes_through(&device.device_type) {
                wire_panel(&mut device);
            }
            made.insert(item.name, device.id.clone());
            added.push(device);
        }
        let id = rack.id.clone();
        document.racks.insert(rack);
        document.devices.extend(added);
        Some(id)
    }

    fn add_cables(&self, document: &mut Document, made: &HashMap<&str, Id>) {
        let port = |document: &Document, (name, number): (&str, usize), rear: bool| {
            let device = document.devices.get(made.get(name)?.as_str())?;
            let front = device.interfaces.get(number.checked_sub(1)?)?;
            let port = if rear { wired_through(device, front)? } else { front };
            Some(PortRef { device_id: device.id.clone(), iface_id: port.id.clone() })
        };
        let (mut patches, mut ties) = (0, 0);
        for cord in self.cords {
            for i in 0..cord.count {
                let rear = cord.metres.is_some();
                let ends = [cord.from, cord.to].map(|(name, n)| port(document, (name, n + i), rear));
                let [Some(a), Some(b)] = ends else { continue };
                let label = if rear {
                    ties += 1;
                    format!("T-{ties:02}")
                } else {
                    patches += 1;
                    format!("P-{patches:03}")
                };
                document.rack_cables.insert(RackCable {
                    label: Some(label),
                    length_ft: cord.metres.map(|m| LengthUnit::Metres.to_feet(m)),
                    ..RackCable::new(a, b, cord.colour)
                });
            }
        }
        if !self.cords.is_empty() {
            fill_lengths(document, LengthUnit::Metres);
        }
    }
}

impl Spot {
    /// Puts a rack here, making the places that are not there yet. `places` are the ones
    /// this site has made: those of the design may only be called the same.
    fn put(&self, document: &mut Document, rack: &Id, places: &mut Vec<Id>) {
        let mut above: Option<Id> = None;
        for (name, kind) in self.path {
            let found = places.iter().find(|id| {
                document.locations.get(id.as_str()).is_some_and(|l| l.name == *name && l.parent_id == above)
            });
            let id = found.cloned().unwrap_or_else(|| {
                let place = Location { parent_id: above.clone(), ..Location::new(*name, kind.clone()) };
                let id = place.id.clone();
                document.locations.insert(place);
                places.push(id.clone());
                id
            });
            above = Some(id);
        }
        let Some(area) = above else { return };
        if !self.note.is_empty() {
            document.locations.update(area.as_str(), |l| l.notes = Some(self.note.to_owned()));
        }
        areas::put(document, std::slice::from_ref(rack), Some(&area), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        analysis::analyse,
        placement::{Slot, Space},
        suggestions::{Focus, Severity},
        testing,
    };

    #[test]
    fn every_template_fits_its_rack_with_nothing_colliding() {
        for template in &TEMPLATES {
            let mut doc = Document::new("t");
            template.add_to(&mut doc).unwrap();
            let items = template.items.len() + template.also.iter().map(|s| s.items.len()).sum::<usize>();
            assert_eq!((doc.devices.len(), doc.racks.len()), (items, template.racks()), "{}", template.key);
            for device in doc.devices.iter() {
                let space = Space::in_document(&doc, device.rack_id.as_ref().unwrap().as_str()).unwrap();
                let slot = Slot::of(device);
                assert_eq!(space.fit(&slot, Some(&device.id)), Ok(()), "{}: {}", template.key, device.name);
                assert!(slot.top() <= i64::from(space.height()));
            }
            for report in analyse(&doc, Focus::default()).racks {
                assert!(!report.budget.over_depth(), "{}: {:?}", template.key, report.budget.too_deep);
            }
        }
        for tier in Tier::ALL {
            assert!(TEMPLATES.iter().any(|t| t.tier == tier));
        }
    }

    #[test]
    fn no_template_starts_with_a_power_or_capacity_problem() {
        for template in &TEMPLATES {
            let mut doc = Document::new("t");
            template.add_to(&mut doc);
            let analysis = analyse(&doc, Focus::default());
            // A small site hangs on its one main switch, and says so.
            let small = analysis.cabling.iter().all(|f| ["rack-spof", "rack-bridge"].contains(&f.code));
            for s in analysis.suggestions {
                let expected = s.severity > Severity::Warn
                    || s.id == "single-corded"
                    || s.id == "cabling-issues" && small;
                assert!(expected, "{}: {} {}", template.key, s.title, s.detail);
            }
        }
    }

    #[test]
    fn a_template_goes_at_the_end_of_the_row_and_leaves_the_rest_alone() {
        let mut doc = testing::document(
            [testing::rack("r1", 42)],
            [testing::racked("a", nexmap_model::DeviceType::Switch, 1, 1)],
            [],
        );
        let id = template("home-lab-6u").unwrap().add_to(&mut doc).unwrap();
        let second = template("ent-core-42u").unwrap().add_to(&mut doc).unwrap();
        let row: Vec<&Id> = crate::racks_in_order(&doc).iter().map(|r| &r.id).collect();
        assert_eq!(row, [&"r1".into(), &id, &second]);
        assert_eq!(doc.devices.get("a").unwrap().ru, Some(1));
    }

    #[test]
    fn every_site_has_its_areas_and_every_cable_that_belongs_to_it() {
        let sites: Vec<_> = TEMPLATES.iter().filter(|t| t.area.is_some()).collect();
        assert!(sites.len() >= 4);
        for site in sites {
            let mut doc = Document::new("t");
            site.add_to(&mut doc);
            let rows = areas::area_rows(&doc);
            assert!(rows.len() >= 2 && rows.iter().all(|r| r.place.is_some()), "{}", site.key);
            assert!(rows.iter().all(|r| !r.note.is_empty() && !r.within.is_empty()), "{}", site.key);
            assert!(rows.iter().all(|r| r.runs > 0 && r.unmeasured == 0), "{}", site.key);
            let varied = rows.iter().any(|r| r.on_wall > 0 || r.racks.len() > 1);
            assert!(varied, "{}", site.key);
            let cables: usize = site.cords.iter().map(|c| c.count).sum();
            assert_eq!(doc.rack_cables.len(), cables, "{}: a port is not there", site.key);
            assert!(doc.rack_cables.iter().all(|c| c.length_ft.is_some()), "{}", site.key);
            let mut used = std::collections::HashSet::new();
            for cable in doc.rack_cables.iter() {
                assert!(
                    used.insert(&cable.a_end) && used.insert(&cable.b_end),
                    "{}: {:?}",
                    site.key,
                    cable.label
                );
                nexmap_engine::fit::check_ports(&doc, &cable.a_end, &cable.b_end).unwrap();
            }
            // Names are what cables and lists go by, so none is there twice.
            let names: std::collections::HashSet<_> = doc.devices.iter().map(|d| &d.name).collect();
            assert_eq!(names.len(), doc.devices.len(), "{}", site.key);
            // Versions since 0.3.0 open it and keep all of it.
            assert!(nexmap_model::to_json(&doc).unwrap().contains("\"minReader\": 8"));
        }
    }

    #[test]
    fn rooms_with_several_racks_are_among_the_examples() {
        let several = |t: &&Template| {
            let mut doc = Document::new("t");
            t.add_to(&mut doc);
            areas::area_rows(&doc).iter().any(|r| r.place.is_some() && r.racks.len() > 1)
        };
        assert!(TEMPLATES.iter().filter(several).count() >= 3);
    }

    #[test]
    fn a_site_added_twice_has_places_of_its_own_each_time() {
        let mut doc = Document::new("t");
        let site = template("site-company").unwrap();
        site.add_to(&mut doc);
        let places = doc.locations.len();
        site.add_to(&mut doc);
        assert_eq!((doc.locations.len(), areas::area_rows(&doc).len()), (2 * places, 4));
    }
}
