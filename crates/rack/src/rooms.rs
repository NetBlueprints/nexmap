//! Rack designs to start a project from: whole ones with their gear and cables, and
//! empty racks to fill.
//!
//! The ready-made ones are those of [`TEMPLATES`], whatever they hold, and a few rooms
//! made here. A template that a room is made from is offered as that room, which has the
//! cables too.

use nexmap_engine::LengthUnit;
use nexmap_model::{Document, PortRef, PostType, PowerFeed, Rack};

use crate::{
    Feed, Width,
    cabling::{connect, fill_lengths},
    catalogue::{RACK_KINDS, RackKind, gear, rack_kind},
    gear::needs_power_cord,
    onto_diagram::plan,
    placement::{Slot, mount_new},
    templates::{TEMPLATES, Template},
};

/// A finished design with its cables.
#[derive(Debug)]
pub struct Room {
    pub key: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    /// The template it takes the place of.
    instead_of: &'static str,
    build: fn(&mut Document, LengthUnit) -> Option<()>,
}

pub static ROOMS: [Room; 5] = [
    Room {
        key: "home-lab",
        label: "Home lab",
        hint: "One 6U cabinet for the wall, cabled",
        instead_of: "home-lab-6u",
        build: home_lab,
    },
    Room {
        key: "office-wall",
        label: "Small office wall rack",
        hint: "15U with two switches, a firewall and Wi-Fi",
        instead_of: "office-idf-12u",
        build: office_wall,
    },
    Room {
        key: "edge-site",
        label: "Edge site",
        hint: "12U for a shop or a branch, with a spare way out",
        instead_of: "",
        build: edge_site,
    },
    Room {
        key: "server-room",
        label: "Server room rack",
        hint: "24U with hosts, storage and two UPS units",
        instead_of: "office-server-room-24u",
        build: server_room,
    },
    Room {
        key: "data-centre-row",
        label: "Data centre row",
        hint: "Four 42U racks in one room: one for the network, three for servers",
        instead_of: "",
        build: data_centre_row,
    },
];

/// The room with this key. One is always there to fall back on.
pub fn room(key: &str) -> Option<&'static Room> {
    ROOMS.iter().find(|r| r.key == key)
}

/// Something ready-made to start from. It may hold several racks.
#[derive(Clone, Copy, Debug)]
pub enum Ready {
    Room(&'static Room),
    Template(&'static Template),
}

/// Everything ready-made there is.
pub fn ready() -> impl Iterator<Item = Ready> {
    let covered = |t: &&Template| ROOMS.iter().any(|r| r.instead_of == t.key);
    ROOMS.iter().map(Ready::Room).chain(TEMPLATES.iter().filter(move |t| !covered(t)).map(Ready::Template))
}

impl Ready {
    pub fn key(self) -> &'static str {
        match self {
            Self::Room(room) => room.key,
            Self::Template(template) => template.key,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Room(room) => room.label,
            Self::Template(template) => template.label,
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Room(room) => room.hint,
            Self::Template(template) => template.hint,
        }
    }

    /// Whether its racks stand in several areas, such as the rooms of an office.
    pub fn is_site(self) -> bool {
        matches!(self, Self::Template(template) if template.area.is_some())
    }

    /// Cables come in lengths of `unit`.
    pub fn document(self, unit: LengthUnit) -> Document {
        match self {
            Self::Room(room) => room.document(unit),
            Self::Template(template) => {
                let mut document = Document::new(template.label);
                let _ = template.add_to(&mut document);
                document
            }
        }
    }

    /// The same design with its gear on the diagram as well, joined as it is cabled.
    /// `None` when there are no cables to go by: the diagram would be a heap of boxes.
    pub fn on_both_sides(self, unit: LengthUnit) -> Option<Document> {
        let mut document = self.document(unit);
        if document.rack_cables.is_empty() {
            return None;
        }
        plan(&document).apply(&mut document);
        Some(document)
    }
}

impl Room {
    pub fn document(&self, unit: LengthUnit) -> Document {
        let mut document = Document::new(self.label);
        let _ = (self.build)(&mut document, unit);
        number(&mut document);
        fill_lengths(&mut document, unit);
        document
    }
}

/// How many racks an empty room starts with.
pub const EMPTY_ROOM: usize = 4;

/// What someone who does not think in rack units would call a kind of rack.
pub fn plain_name(kind: &RackKind) -> &'static str {
    match kind.posts {
        PostType::Wall | PostType::WallSwing => "Wall cabinet",
        PostType::WallOpen => "Wall frame",
        PostType::BracketUp => "Vertical bracket",
        PostType::TwoPost | PostType::OpenFrame => "Open frame",
        _ => "Floor cabinet",
    }
}

/// The empty racks to begin with: floor cabinets, an open frame, then those for the wall,
/// each from the tallest down. They fit in one row. A rack becomes any other kind later.
pub fn empty_kinds() -> Vec<&'static RackKind> {
    const FIRST: [&str; 7] =
        ["std-42u", "std-24u-deep", "open-42u", "wall-18u", "wall-12u", "wall-9u", "wall-6u"];
    FIRST.iter().filter_map(|key| rack_kind(key)).collect()
}

/// The vertical brackets to begin with, from the smallest up.
pub fn empty_brackets() -> Vec<&'static RackKind> {
    RACK_KINDS.iter().filter(|k| k.posts == PostType::BracketUp).collect()
}

/// One empty rack of a kind.
pub fn empty_rack(kind: &RackKind) -> Document {
    let mut document = Document::new("Untitled");
    document.racks.insert(Rack { order: Some(0.), ..kind.rack("Rack 1") });
    document
}

/// A room of empty full-size racks.
pub fn empty_room() -> Document {
    let mut document = Document::new("Untitled");
    let room = crate::areas::make(&mut document, "Server room", None, None);
    let Some(kind) = rack_kind("std-42u") else { return document };
    for i in 0..EMPTY_ROOM {
        let location_id = Some(room.clone());
        document.racks.insert(Rack {
            order: Some(i as f64),
            location_id,
            ..kind.rack(format!("Rack {}", i + 1))
        });
    }
    document
}

/// Cable colours by what runs in them.
const UPLINK: &str = "#eab308";
const ACCESS: &str = "#2563eb";
const SERVER: &str = "#059669";
const EDGE: &str = "#ea580c";

/// One unit: its lowest rack unit, the gear, and its name.
type Unit = (i32, &'static str, &'static str);

/// How the gear of a rack is corded.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Cords {
    /// Everything on one feed.
    One,
    /// Two feeds, and only what is built with two supplies is on both.
    AsBuilt,
    /// Everything on both.
    Both,
}

/// Stands a rack at the end of the row, with its gear. With two feeds, each strip and UPS
/// is on one of them.
fn stand(d: &mut Document, kind: &str, name: &str, cords: Cords, prefix: &str, units: &[Unit]) -> Option<()> {
    let kind = rack_kind(kind)?;
    let mut rack = kind.rack(name);
    rack.order = Some(d.racks.len() as f64);
    let id = rack.id.clone();
    d.racks.insert(rack);
    let feeds = if cords == Cords::One { 1 } else { 2 };
    let on = |feed: usize| PowerFeed::from(Feed::BOTH[feed % feeds]);
    let (mut strips, mut spares, mut turn) = (0, 0, 0);
    for (ru, key, name) in units {
        let gear = gear(key)?;
        let mut slot = gear.slot(*ru, gear.span_in(kind.height));
        let strip = gear.rail && !gear.cable_manager;
        if strip && strips == 1 {
            slot = Slot { width: Width::Left, ..slot };
        }
        let made = mount_new(d, gear, id.as_str(), &slot).ok()?;
        let feed = if strip {
            strips += 1;
            Some(on(strips - 1))
        } else if key.starts_with("ups") {
            spares += 1;
            Some(on(spares - 1))
        } else {
            d.devices.get(made.as_str()).filter(|device| needs_power_cord(device)).and_then(|device| {
                match cords {
                    Cords::One => None,
                    Cords::AsBuilt => Some(crate::backs::as_built(device, &mut turn)),
                    Cords::Both => Some(PowerFeed::Both),
                }
            })
        };
        d.devices.update(made.as_str(), |device| {
            device.name = format!("{prefix}{name}");
            crate::backs::on_feeds(device, feed);
        });
    }
    Some(())
}

/// Patches two devices by name. Every name in these designs is used once.
fn patch(d: &mut Document, a: (&str, usize), b: (&str, usize), colour: &str, unit: LengthUnit) {
    let port = |(name, index): (&str, usize)| {
        let device = d.devices.iter().find(|d| d.name == name)?;
        Some(PortRef { device_id: device.id.clone(), iface_id: device.interfaces.get(index)?.id.clone() })
    };
    if let (Some(a), Some(b)) = (port(a), port(b)) {
        // A port that is taken stays as it is.
        let _ = connect(d, a, b, colour, unit);
    }
}

fn number(d: &mut Document) {
    let ids: Vec<_> = d.rack_cables.ids().cloned().collect();
    for (i, id) in ids.iter().enumerate() {
        d.rack_cables.update(id.as_str(), |c| c.label = Some(format!("C-{:03}", i + 1)));
    }
}

fn home_lab(d: &mut Document, unit: LengthUnit) -> Option<()> {
    const GEAR: [Unit; 5] = [
        (6, "patch-24", "patch-01"),
        (5, "sw-8", "home-sw"),
        (4, "router", "edge-rtr"),
        (3, "server-short", "lab-01"),
        (1, "ups-1u", "ups-01"),
    ];
    stand(d, "wall-6u", "Home lab", Cords::One, "", &GEAR)?;
    patch(d, ("edge-rtr", 1), ("home-sw", 0), UPLINK, unit);
    patch(d, ("lab-01", 0), ("home-sw", 1), SERVER, unit);
    patch(d, ("lab-01", 1), ("home-sw", 2), SERVER, unit);
    Some(())
}

fn office_wall(d: &mut Document, unit: LengthUnit) -> Option<()> {
    const GEAR: [Unit; 13] = [
        (15, "patch-48", "patch-01"),
        (14, "sw-48", "access-01"),
        (13, "sw-48", "access-02"),
        (12, "cable-mgr", "cm-01"),
        (11, "router", "router-01"),
        (10, "firewall", "fw-01"),
        (9, "wlc", "wifi-01"),
        (7, "server-short", "srv-01"),
        (6, "server-short", "srv-02"),
        (2, "ups-1u", "ups-02"),
        (1, "ups-1u", "ups-01"),
        (1, "pdu", "pdu-01"),
        (1, "pdu", "pdu-02"),
    ];
    stand(d, "wall-15u", "Office", Cords::AsBuilt, "", &GEAR)?;
    patch(d, ("router-01", 1), ("fw-01", 0), EDGE, unit);
    patch(d, ("fw-01", 1), ("access-01", 47), UPLINK, unit);
    // To each of the switches, so that the loss of one leaves the other its way out.
    patch(d, ("fw-01", 2), ("access-02", 46), UPLINK, unit);
    patch(d, ("access-01", 46), ("access-02", 47), UPLINK, unit);
    patch(d, ("wifi-01", 0), ("access-01", 40), ACCESS, unit);
    for (i, server) in ["srv-01", "srv-02"].into_iter().enumerate() {
        patch(d, (server, 0), ("access-01", i), SERVER, unit);
        patch(d, (server, 1), ("access-02", i), SERVER, unit);
    }
    Some(())
}

fn edge_site(d: &mut Document, unit: LengthUnit) -> Option<()> {
    const GEAR: [Unit; 11] = [
        (12, "patch-24", "patch-01"),
        (11, "sw-24", "sw-01"),
        (10, "cable-mgr", "cm-01"),
        (9, "sdwan", "edge-01"),
        (8, "cellular", "lte-01"),
        (7, "firewall", "fw-01"),
        (6, "wlc", "wifi-01"),
        (4, "server-short", "edge-srv-01"),
        (1, "ups-1u", "ups-01"),
        (1, "pdu", "pdu-01"),
        (1, "pdu", "pdu-02"),
    ];
    stand(d, "wall-12u", "Edge", Cords::AsBuilt, "", &GEAR)?;
    patch(d, ("edge-01", 0), ("fw-01", 0), EDGE, unit);
    patch(d, ("lte-01", 0), ("edge-01", 1), EDGE, unit);
    // The spare way out goes on when the usual box is what fails.
    patch(d, ("lte-01", 1), ("fw-01", 2), EDGE, unit);
    patch(d, ("fw-01", 1), ("sw-01", 23), UPLINK, unit);
    patch(d, ("fw-01", 3), ("sw-01", 22), UPLINK, unit);
    patch(d, ("wifi-01", 0), ("sw-01", 16), ACCESS, unit);
    patch(d, ("edge-srv-01", 0), ("sw-01", 0), SERVER, unit);
    patch(d, ("edge-srv-01", 1), ("sw-01", 1), SERVER, unit);
    Some(())
}

fn server_room(d: &mut Document, unit: LengthUnit) -> Option<()> {
    const GEAR: [Unit; 16] = [
        (24, "patch-48", "patch-01"),
        (23, "patch-48", "patch-02"),
        (22, "cable-mgr", "cm-01"),
        (21, "sw-48", "access-01"),
        (20, "sw-48", "access-02"),
        (18, "sw-core", "core-01"),
        (17, "router", "router-01"),
        (16, "firewall", "fw-01"),
        (15, "lb", "lb-01"),
        (13, "server-2u", "esxi-01"),
        (11, "server-2u", "esxi-02"),
        (7, "storage", "san-01"),
        (1, "ups", "ups-01"),
        (3, "ups", "ups-02"),
        (1, "pdu-full", "pdu-a"),
        (1, "pdu-full", "pdu-b"),
    ];
    stand(d, "std-24u-deep", "Server room", Cords::Both, "", &GEAR)?;
    patch(d, ("router-01", 1), ("fw-01", 0), EDGE, unit);
    patch(d, ("fw-01", 1), ("core-01", 0), EDGE, unit);
    patch(d, ("lb-01", 0), ("core-01", 1), SERVER, unit);
    patch(d, ("lb-01", 1), ("core-01", 2), SERVER, unit);
    for (i, access) in ["access-01", "access-02"].into_iter().enumerate() {
        patch(d, (access, 47), ("core-01", 22 + i), UPLINK, unit);
    }
    for (i, host) in ["esxi-01", "esxi-02", "san-01"].into_iter().enumerate() {
        patch(d, (host, 0), ("core-01", 4 + i * 2), SERVER, unit);
        patch(d, (host, 1), ("core-01", 5 + i * 2), SERVER, unit);
    }
    Some(())
}

fn data_centre_row(d: &mut Document, unit: LengthUnit) -> Option<()> {
    const NETWORK: [Unit; 16] = [
        (42, "patch-48", "patch-01"),
        (41, "patch-48", "patch-02"),
        (40, "cable-mgr", "cm-01"),
        (38, "sw-core", "core-01"),
        (36, "sw-core", "core-02"),
        (35, "cable-mgr", "cm-02"),
        (34, "router", "border-01"),
        (33, "router", "border-02"),
        (32, "firewall", "fw-01"),
        (31, "firewall", "fw-02"),
        (30, "lb", "lb-01"),
        (29, "lb", "lb-02"),
        (28, "cable-mgr", "cm-03"),
        (26, "server-1u", "mgmt-01"),
        (1, "pdu-full", "pdu-a"),
        (1, "pdu-full", "pdu-b"),
    ];
    const SERVERS: [Unit; 13] = [
        (42, "sw-48", "leaf-1"),
        (41, "sw-48", "leaf-2"),
        (40, "cable-mgr", "cm"),
        (38, "server-2u", "srv-8"),
        (36, "server-2u", "srv-7"),
        (34, "server-2u", "srv-6"),
        (32, "server-2u", "srv-5"),
        (28, "server-1u", "srv-4"),
        (27, "server-1u", "srv-3"),
        (26, "server-1u", "srv-2"),
        (25, "server-1u", "srv-1"),
        (1, "pdu-full", "pdu-a"),
        (1, "pdu-full", "pdu-b"),
    ];
    stand(d, "std-42u", "A01 Network", Cords::Both, "a01-", &NETWORK)?;
    for (i, core) in ["a01-core-01", "a01-core-02"].into_iter().enumerate() {
        for (at, name) in ["a01-border-01", "a01-border-02"].into_iter().enumerate() {
            patch(d, (name, i), (core, at), EDGE, unit);
        }
        for (at, name) in ["a01-fw-01", "a01-fw-02"].into_iter().enumerate() {
            patch(d, (name, i), (core, 2 + at), EDGE, unit);
        }
        for (at, name) in ["a01-lb-01", "a01-lb-02"].into_iter().enumerate() {
            patch(d, (name, i), (core, 4 + at), SERVER, unit);
        }
        patch(d, ("a01-mgmt-01", i), (core, 6), SERVER, unit);
    }
    patch(d, ("a01-core-01", 23), ("a01-core-02", 23), UPLINK, unit);
    for rack in 2..=4 {
        let prefix = format!("a{rack:02}-");
        stand(d, "std-42u", &format!("A{rack:02} Servers"), Cords::Both, &prefix, &SERVERS)?;
        for leaf in 1..=2 {
            let name = format!("{prefix}leaf-{leaf}");
            // The first leaf of each rack goes to one core and the second to the other, so
            // either half can fail, and nothing closes a loop between the switches.
            let core = format!("a01-core-0{leaf}");
            for up in 0..2 {
                patch(d, (&name, 46 + up), (&core, 8 + (rack - 2) * 2 + up), UPLINK, unit);
            }
            for server in 1..=8 {
                patch(d, (&format!("{prefix}srv-{server}"), leaf - 1), (&name, server - 1), SERVER, unit);
            }
        }
    }
    let hall = crate::areas::make(d, "Data hall", None, None);
    let racks: Vec<_> = d.racks.ids().cloned().collect();
    crate::areas::put(d, &racks, Some(&hall), None);
    Some(())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::{
        analysis::analyse,
        catalogue::RACK_KINDS,
        placement::Space,
        suggestions::{Focus, Severity},
    };

    #[test]
    fn nothing_ready_made_opens_in_red() {
        use crate::health::Band;
        let mut poor = Vec::new();
        for ready in ready().chain(ROOMS.iter().map(Ready::Room)) {
            let one = ready.document(LengthUnit::Metres);
            for document in [Some(one), ready.on_both_sides(LengthUnit::Metres)].into_iter().flatten() {
                let analysis = analyse(&document, Focus::default());
                for rack in document.racks.iter() {
                    let Some(report) = analysis.rack(rack.id.as_str()) else { continue };
                    let health = &report.health;
                    let notes: Vec<String> =
                        health.parts.iter().map(|p| format!("{:.2} {}", p.score, p.note)).collect();
                    if health.band() == Some(Band::Poor) {
                        poor.push(format!(
                            "{} / {}: {} {notes:?}",
                            ready.key(),
                            rack.name,
                            health.score.unwrap()
                        ));
                    }
                }
            }
        }
        assert!(poor.is_empty(), "{poor:#?}");
    }

    #[test]
    fn every_room_fits_is_cabled_and_starts_without_a_problem() {
        for room in &ROOMS {
            let d = room.document(LengthUnit::Metres);
            assert_eq!(d.project.name, room.label);
            for rack in d.racks.iter() {
                let space = Space::in_document(&d, rack.id.as_str()).unwrap();
                for device in d.devices.iter().filter(|x| x.rack_id.as_ref() == Some(&rack.id)) {
                    assert_eq!(space.fit(&Slot::of(device), Some(&device.id)), Ok(()), "{}", device.name);
                }
            }
            let names: HashSet<_> = d.devices.iter().map(|d| &d.name).collect();
            assert_eq!(names.len(), d.devices.len(), "{}", room.key);
            assert!(d.rack_cables.iter().all(|c| c.length_ft.is_some() && c.label.is_some()));
            for s in analyse(&d, Focus::default()).suggestions {
                // One switch or one cord is what a small site has, and worth being told.
                let small = s.id == "single-corded" || s.detail.contains("single point of failure");
                let fine = s.severity > Severity::Warn || (small && room.key != "data-centre-row");
                assert!(fine, "{}: {} {}", room.key, s.title, s.detail);
            }
        }
        let held = |d: Document| (d.racks.len(), d.devices.len(), d.rack_cables.len());
        let held: Vec<_> = ROOMS.iter().map(|r| held(r.document(LengthUnit::Metres))).collect();
        assert_eq!(held, [(1, 5, 3), (1, 13, 9), (1, 11, 8), (1, 16, 12), (4, 55, 75)]);
    }

    #[test]
    fn whatever_is_ready_made_can_be_started_from() {
        let keys: Vec<_> = ready().map(Ready::key).collect();
        assert_eq!(keys.iter().collect::<HashSet<_>>().len(), keys.len());
        for room in ROOMS.iter().filter(|r| !r.instead_of.is_empty()) {
            assert!(TEMPLATES.iter().any(|t| t.key == room.instead_of), "{}", room.key);
        }
        for template in &TEMPLATES {
            let there = keys.contains(&template.key) || ROOMS.iter().any(|r| r.instead_of == template.key);
            assert!(there, "{}", template.key);
        }
        for start in ready() {
            let racks = start.document(LengthUnit::Metres);
            assert!(!racks.racks.is_empty() && !racks.devices.is_empty(), "{}", start.key());
            assert!(racks.links.is_empty() && racks.devices.iter().all(|d| d.is_parked()), "{}", start.key());
            let Some(both) = start.on_both_sides(LengthUnit::Metres) else { continue };
            assert!(!both.links.is_empty() && both.is_drawn(), "{}", start.key());
            assert!(plan(&both).is_empty(), "{}", start.key());
        }
    }

    #[test]
    fn empty_ones_have_racks_and_nothing_else() {
        for kind in empty_kinds().into_iter().chain(empty_brackets()) {
            let d = empty_rack(kind);
            assert_eq!((d.racks.len(), d.devices.len()), (1, 0));
        }
        assert_eq!(empty_kinds().len(), 7);
        assert!(empty_kinds().iter().any(|k| k.posts == PostType::Wall));
        assert_eq!(empty_room().racks.len(), EMPTY_ROOM);
        let names: HashSet<_> = RACK_KINDS.iter().map(plain_name).collect();
        assert_eq!((names.len(), empty_brackets().len()), (5, 6));
    }
}
