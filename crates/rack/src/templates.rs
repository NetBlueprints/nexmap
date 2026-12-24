//! Complete racks to start from.

use nexmap_model::{Device, Document, Id, PowerFeed};

use crate::{
    catalogue::{gear, rack_kind},
    gear::{Feed, Side, Width, home_layer, is_pdu, needs_power_cord},
    placement::next_strip_feed,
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
}

const fn at(ru: i32, gear: &'static str, name: &'static str) -> Item {
    Item { gear, ru, name, feed: None, channel: Width::Right }
}
const fn on(feed: Feed, item: Item) -> Item {
    Item { feed: Some(feed), ..item }
}
/// Strips for feeds A and B, in the right and left rear channels.
const STRIP_A: Item = on(Feed::A, at(1, "pdu-full", "pdu-a"));
const STRIP_B: Item = Item { channel: Width::Left, ..on(Feed::B, at(1, "pdu-full", "pdu-b")) };

pub static TEMPLATES: [Template; 7] = [
    Template {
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
    Template {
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
    Template {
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
    Template {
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
    Template {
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
    Template {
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
];

/// Finds a template by its key.
pub fn template(key: &str) -> Option<&'static Template> {
    TEMPLATES.iter().find(|t| t.key == key)
}

impl Template {
    /// Adds the rack, with its gear, at the end of the row. Returns the rack's id.
    pub fn add_to(&self, document: &mut Document) -> Option<Id> {
        let kind = rack_kind(self.rack)?;
        let layer = home_layer(document);
        let last = document
            .racks
            .iter()
            .enumerate()
            .map(|(i, r)| r.order.unwrap_or(i as f64))
            .max_by(f64::total_cmp);
        let mut rack = kind.rack(self.rack_name);
        rack.order = Some(last.map_or(0., |last| last + 1.));
        let mut added: Vec<Device> = Vec::with_capacity(self.items.len());
        for item in self.items {
            let Some(gear) = gear(item.gear) else { continue };
            let slot = gear.slot(item.ru, gear.span_in(kind.height));
            let width = if gear.rail { item.channel } else { Width::Full };
            let mut device = Device {
                rack_id: Some(rack.id.clone()),
                ru: Some(slot.ru),
                ru_span: Some(slot.span),
                side: Some(Side::into(slot.side)),
                bay: Some(width.into()),
                ..gear.device(item.name, layer.clone())
            };
            device.power_feed = match item.feed {
                Some(feed) => Some(feed.into()),
                None if is_pdu(&device) => Some(next_strip_feed(&added).into()),
                None if self.dual_corded && needs_power_cord(&device) => Some(PowerFeed::Both),
                None => None,
            };
            added.push(device);
        }
        let id = rack.id.clone();
        document.racks.insert(rack);
        document.devices.extend(added);
        Some(id)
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
            let id = template.add_to(&mut doc).unwrap();
            assert_eq!(doc.devices.len(), template.items.len(), "{}", template.key);
            let space = Space::in_document(&doc, id.as_str()).unwrap();
            for device in doc.devices.iter() {
                let slot = Slot::of(device);
                assert_eq!(space.fit(&slot, Some(&device.id)), Ok(()), "{}: {}", template.key, device.name);
                assert!(slot.top() <= i64::from(space.height()));
            }
            let budget = &analyse(&doc, Focus::default()).racks[0].budget;
            assert!(!budget.over_depth(), "{}", template.key);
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
            for s in analyse(&doc, Focus::default()).suggestions {
                let expected = s.severity > Severity::Warn || s.id == "single-corded";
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
}
