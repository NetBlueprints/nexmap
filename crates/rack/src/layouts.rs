//! Ready-made ports and parts: single parts to put in a device, whole devices by kind, and
//! known models.
//!
//! What a kind has is what most devices of that kind have. What a model has comes from its
//! maker's public documents, named beside it. The counts were compared with the public
//! device type library of NetBox. Where a document does not say what an inlet or a bay
//! takes, neither does the layout.

use std::{collections::HashSet, sync::LazyLock};

use nexmap_model::{Device, DeviceType, Id, PartKind, Point, PortLayout, Redundancy};

use crate::{
    gear::{Side, is_full_depth},
    parts::{self, PartError, Spec},
    placement::{Slot, belongs_in_a_rack},
};

/// A part on offer, for the list in the editor of ports and parts.
#[derive(Clone, Copy, Debug)]
pub struct ReadyPart {
    pub key: &'static str,
    pub label: &'static str,
    kind: PartWord,
    /// What it is called on the device.
    name: &'static str,
    count: usize,
    connector: &'static str,
    speed: &'static str,
    pattern: &'static str,
    first: usize,
    watts: f64,
    hot: bool,
}

/// The kinds of part, in a form that constants can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PartWord {
    Ports,
    Supply,
    Card,
    Storage,
    Management,
    Console,
    Usb,
    Stacking,
    Uplinks,
    LineCard,
    Fans,
}

impl PartWord {
    fn kind(self) -> PartKind {
        match self {
            Self::Ports => PartKind::Ports,
            Self::Supply => PartKind::Supply,
            Self::Card => PartKind::NetworkCard,
            Self::Storage => PartKind::StorageAdapter,
            Self::Management => PartKind::Management,
            Self::Console => PartKind::Console,
            Self::Usb => PartKind::Usb,
            Self::Stacking => PartKind::Stacking,
            Self::Uplinks => PartKind::Uplinks,
            Self::LineCard => PartKind::LineCard,
            Self::Fans => PartKind::Fans,
        }
    }
}

const fn part(
    key: &'static str,
    label: &'static str,
    kind: PartWord,
    name: &'static str,
    (count, connector, speed): (usize, &'static str, &'static str),
    pattern: &'static str,
) -> ReadyPart {
    ReadyPart { key, label, kind, name, count, connector, speed, pattern, first: 1, watts: 0., hot: false }
}

const fn supply(
    key: &'static str,
    label: &'static str,
    inlet: &'static str,
    watts: f64,
    hot: bool,
) -> ReadyPart {
    ReadyPart { watts, hot, ..part(key, label, PartWord::Supply, "", (1, inlet, ""), "PSU {n}") }
}

impl ReadyPart {
    /// What to make of it in a device: names go on from those that are there.
    pub fn spec(&self, device: &Device) -> Spec {
        let mut spec = Spec {
            kind: self.kind.kind(),
            name: self.name.to_owned(),
            count: self.count,
            connector: self.connector.to_owned(),
            speed: self.speed.to_owned(),
            pattern: self.pattern.to_owned(),
            first: self.first,
            rows: None,
            watts: (self.watts > 0.).then_some(self.watts),
            hot_swap: self.hot,
        };
        spec.first = parts::next_number(device, &spec.pattern).max(self.first);
        if self.kind == PartWord::Supply {
            spec.name = spec.pattern.replace("{n}", &spec.first.to_string());
        }
        spec
    }

    pub fn kind(&self) -> PartKind {
        self.kind.kind()
    }

    /// An empty place for a card.
    pub(crate) fn is_slot(&self) -> bool {
        self.kind == PartWord::Card && self.count == 0
    }
}

/// The parts to choose from, in the order they are listed.
pub static PARTS: [ReadyPart; 32] = {
    use PartWord::*;
    [
        supply("psu", "Power supply, 750 W, hot-swap", "C14 inlet", 750., true),
        supply("psu-large", "Power supply, 1600 W, hot-swap", "C14 inlet", 1600., true),
        supply("psu-c20", "Power supply, 3000 W, C20 inlet", "C20 inlet", 3000., true),
        supply("psu-fixed", "Power inlet, built in", "C14 inlet", 0., false),
        supply("psu-dc", "Power supply, direct current", "DC inlet", 0., true),
        part("nic-2-rj45", "Network card, 2× RJ45 1G", Card, "", (2, "RJ45", "1G"), "eth{n}"),
        part("nic-4-rj45", "Network card, 4× RJ45 1G", Card, "", (4, "RJ45", "1G"), "eth{n}"),
        part("nic-2-10gt", "Network card, 2× RJ45 10G", Card, "", (2, "RJ45", "10G"), "eth{n}"),
        part("nic-2-sfpp", "Network card, 2× SFP+", Card, "", (2, "SFP+", "10G"), "eth{n}"),
        part("nic-4-sfpp", "Network card, 4× SFP+", Card, "", (4, "SFP+", "10G"), "eth{n}"),
        part("nic-2-sfp28", "Network card, 2× SFP28", Card, "", (2, "SFP28", "25G"), "eth{n}"),
        part("nic-2-qsfp28", "Network card, 2× QSFP28", Card, "", (2, "QSFP28", "100G"), "eth{n}"),
        part(
            "hba-16",
            "Storage adapter, 2× 16G Fibre Channel",
            Storage,
            "HBA",
            (2, "16GFC SFP+", "16G"),
            "fc{n}",
        ),
        part(
            "hba-32",
            "Storage adapter, 2× 32G Fibre Channel",
            Storage,
            "HBA",
            (2, "32GFC SFP28", "32G"),
            "fc{n}",
        ),
        part("idrac", "Management port, iDRAC", Management, "iDRAC", (1, "RJ45", "1G"), "iDRAC"),
        part("ilo", "Management port, iLO", Management, "iLO", (1, "RJ45", "1G"), "iLO"),
        part("xcc", "Management port, XCC", Management, "XCC", (1, "RJ45", "1G"), "XCC"),
        part("ipmi", "Management port, IPMI", Management, "IPMI", (1, "RJ45", "1G"), "IPMI"),
        part("mgmt", "Management port", Management, "Mgmt", (1, "RJ45", "1G"), "Mgmt"),
        part("console-rj45", "Console port, RJ45", Console, "Console", (1, "Console RJ45", ""), "Console"),
        part("console-usb", "Console port, USB", Console, "Console", (1, "Console USB", ""), "Console USB"),
        part("console-db9", "Serial port, DB9", Console, "Serial", (1, "Console DB9", ""), "Serial"),
        part("usb", "USB, 2 ports", Usb, "USB", (2, "USB", ""), "USB {n}"),
        part("stack", "Stacking, 2 ports", Stacking, "Stacking", (2, "Stacking", ""), "Stack {n}"),
        part(
            "stack-480",
            "Stacking, 2× StackWise-480",
            Stacking,
            "Stacking",
            (2, "StackWise-480", ""),
            "Stack {n}",
        ),
        part("up-4-sfpp", "Uplink module, 4× SFP+", Uplinks, "Uplinks", (4, "SFP+", "10G"), "Te1/1/{n}"),
        part(
            "up-2-qsfp28",
            "Uplink module, 2× QSFP28",
            Uplinks,
            "Uplinks",
            (2, "QSFP28", "100G"),
            "Hu1/1/{n}",
        ),
        part("up-8-sfpp", "Uplink module, 8× SFP+", Uplinks, "Uplinks", (8, "SFP+", "10G"), "Te1/1/{n}"),
        part("card-48-rj45", "Line card, 48× RJ45", LineCard, "", (48, "RJ45", "1G"), "Gi1/{n}"),
        part("card-24-sfpp", "Line card, 24× SFP+", LineCard, "", (24, "SFP+", "10G"), "Te1/{n}"),
        part("card-16-qsfp28", "Line card, 16× QSFP28", LineCard, "", (16, "QSFP28", "100G"), "Hu1/{n}"),
        ReadyPart { hot: true, ..part("fans", "Fan tray", Fans, "Fans", (0, "", ""), "") },
    ]
};

impl ReadyPart {
    /// Whether a device can have it. A telephone has no supplies to swap, no line cards and no slot
    /// for a card.
    pub fn suits(&self, device: &Device) -> bool {
        use PartWord::*;
        let in_a_rack =
            self.hot || matches!(self.kind, Card | Storage | Management | Stacking | Uplinks | LineCard);
        !in_a_rack
            || belongs_in_a_rack(device)
            || is_full_depth(&device.device_type)
            || device.device_type == DeviceType::EndUser && self.kind == Card
    }
}

pub fn ready_part(key: &str) -> Option<&'static ReadyPart> {
    PARTS.iter().find(|p| p.key == key)
}

/// Puts a part on one side, in the first free place.
pub(crate) fn place(device: &mut Device, part: &ReadyPart, side: Side) -> Result<Id, PartError> {
    let spec = part.spec(device);
    parts::add(device, &spec, side, None)
}

/// Puts a part from the list in a device.
pub fn add_ready(
    device: &mut Device,
    part: &ReadyPart,
    side: Side,
    at: Option<Point>,
) -> Result<Id, PartError> {
    parts::adopt(device);
    let spec = part.spec(device);
    parts::add_one(device, &spec, side, at)
}

/// Where a part of a layout stands.
#[derive(Clone, Copy, Debug)]
enum Spot {
    /// The front, so many millimetres from the left edge.
    Front(f64),
    /// The front, at the right end.
    FrontEnd,
    /// The back, from the left, after what is there.
    Rear,
    /// The back, at a place: millimetres from the left and from the top.
    RearBy(f64, f64),
}
use Spot::*;

/// One part of a ready-made layout.
#[derive(Clone, Copy, Debug)]
struct Piece {
    part: ReadyPart,
    at: Spot,
    rows: u8,
    empty: bool,
}

const fn put(part: ReadyPart, at: Spot) -> Piece {
    Piece { part, at, rows: 0, empty: false }
}
const fn bay(part: ReadyPart, at: Spot) -> Piece {
    Piece { part, at, rows: 0, empty: true }
}
const fn rows(piece: Piece, rows: u8) -> Piece {
    Piece { rows, ..piece }
}

const fn block(ports: (usize, &'static str, &'static str), pattern: &'static str) -> ReadyPart {
    part("", "", PartWord::Ports, "", ports, pattern)
}
const fn from(first: usize, part: ReadyPart) -> ReadyPart {
    ReadyPart { first, ..part }
}
const fn named(name: &'static str, part: ReadyPart) -> ReadyPart {
    ReadyPart { name, ..part }
}
pub(crate) const fn psu(inlet: &'static str, watts: f64) -> ReadyPart {
    supply("", "", inlet, watts, true)
}
pub(crate) const fn built_in(inlet: &'static str) -> ReadyPart {
    supply("", "", inlet, 0., false)
}
pub(crate) const fn mgmt(name: &'static str) -> ReadyPart {
    part("", "", PartWord::Management, name, (1, "RJ45", "1G"), name)
}
pub(crate) const CONSOLE: ReadyPart =
    part("", "", PartWord::Console, "Console", (1, "Console RJ45", ""), "Console");
pub(crate) const SERIAL: ReadyPart =
    part("", "", PartWord::Console, "Serial", (1, "Console DB9", ""), "Serial");
pub(crate) const fn usb(count: usize) -> ReadyPart {
    part("", "", PartWord::Usb, "USB", (count, "USB", ""), "USB {n}")
}
const fn card(
    count: usize,
    connector: &'static str,
    speed: &'static str,
    pattern: &'static str,
) -> ReadyPart {
    part("", "", PartWord::Card, "", (count, connector, speed), pattern)
}
pub(crate) const SLOT: ReadyPart = named("Card slot", card(0, "", "", ""));
/// What most UPS units have at the back.
pub(crate) const UPS_OUTLETS: ReadyPart =
    part("", "", PartWord::Ports, "Outlets", (8, "C13 outlet", ""), "C13-{n}");
const FANS: ReadyPart = ReadyPart { hot: true, ..part("", "", PartWord::Fans, "Fans", (0, "", ""), "") };
const fn stacking(connector: &'static str) -> ReadyPart {
    part("", "", PartWord::Stacking, "Stacking", (2, connector, ""), "Stack {n}")
}
const fn uplinks(
    count: usize,
    connector: &'static str,
    speed: &'static str,
    pattern: &'static str,
) -> ReadyPart {
    part("", "", PartWord::Uplinks, "Uplinks", (count, connector, speed), pattern)
}

/// The ports and parts of a kind of device, or of a model.
#[derive(Debug)]
pub struct Ready {
    pub key: &'static str,
    pub label: &'static str,
    /// The type it is for. Others may have it too.
    pub device_type: &'static DeviceType,
    pub span: i32,
    /// The name in [`crate::models::MODELS`], for a layout of one model.
    pub model: Option<&'static str>,
    spare: Spare,
    pieces: &'static [Piece],
}

const fn ready(
    key: &'static str,
    label: &'static str,
    device_type: &'static DeviceType,
    span: i32,
    pieces: &'static [Piece],
) -> Ready {
    Ready { key, label, device_type, span, model: None, spare: Spare::Unsaid, pieces }
}
const fn model(
    name: &'static str,
    device_type: &'static DeviceType,
    span: i32,
    pieces: &'static [Piece],
) -> Ready {
    Ready { model: Some(name), ..ready(name, name, device_type, span, pieces) }
}
impl Ready {
    const fn spare(self, spare: Spare) -> Self {
        Self { spare, ..self }
    }
}

/// [`Redundancy`] in a form that constants can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spare {
    Unsaid,
    One,
    Double,
}

/// Where the ports of a 48-port front begin, so that four uplinks still fit beside them.
const FULL: Spot = Front(69.);

pub static READY: [Ready; 28] = {
    use DeviceType::*;
    use Spare::{Double, One};
    [
        ready(
            "server-1u-1",
            "Server, 1U, one supply",
            &Server,
            1,
            &[
                put(mgmt("Mgmt"), Rear),
                put(usb(2), Rear),
                put(block((2, "RJ45", "1G"), "eth{n}"), Rear),
                bay(SLOT, Rear),
                put(psu("C14 inlet", 500.), Rear),
            ],
        ),
        ready(
            "server-1u-2",
            "Server, 1U, two supplies",
            &Server,
            1,
            &[
                put(mgmt("Mgmt"), Rear),
                put(usb(2), Rear),
                put(block((2, "RJ45", "1G"), "eth{n}"), Rear),
                put(card(2, "SFP28", "25G", "nic{n}"), Rear),
                put(psu("C14 inlet", 800.), Rear),
                put(from(2, psu("C14 inlet", 800.)), Rear),
            ],
        )
        .spare(One),
        ready(
            "server-2u-2",
            "Server, 2U, two supplies",
            &Server,
            2,
            &[
                put(mgmt("Mgmt"), RearBy(3., 60.)),
                put(usb(2), RearBy(32., 60.)),
                put(block((2, "RJ45", "1G"), "eth{n}"), RearBy(66., 60.)),
                put(card(2, "SFP28", "25G", "nic{n}"), RearBy(3., 2.)),
                bay(SLOT, RearBy(3., 24.)),
                bay(SLOT, RearBy(128., 2.)),
                bay(SLOT, RearBy(128., 24.)),
                put(psu("C14 inlet", 1100.), RearBy(394., 46.)),
                put(from(2, psu("C14 inlet", 1100.)), RearBy(394., 3.)),
            ],
        )
        .spare(One),
        ready(
            "server-4u-4",
            "Server, 4U, four supplies",
            &Server,
            4,
            &[
                put(mgmt("Mgmt"), RearBy(3., 150.)),
                put(usb(2), RearBy(32., 150.)),
                put(block((2, "RJ45", "10G"), "eth{n}"), RearBy(66., 150.)),
                put(card(2, "QSFP28", "100G", "nic{n}"), RearBy(3., 2.)),
                put(from(3, card(2, "QSFP28", "100G", "nic{n}")), RearBy(3., 24.)),
                bay(SLOT, RearBy(3., 46.)),
                bay(SLOT, RearBy(3., 68.)),
                put(psu("C20 inlet", 2700.), RearBy(394., 134.)),
                put(from(2, psu("C20 inlet", 2700.)), RearBy(394., 90.)),
                put(from(3, psu("C20 inlet", 2700.)), RearBy(394., 46.)),
                put(from(4, psu("C20 inlet", 2700.)), RearBy(394., 3.)),
            ],
        )
        .spare(Double),
        ready(
            "tower",
            "Tower server or PC",
            &Server,
            4,
            &[
                put(built_in("C14 inlet"), RearBy(420., 4.)),
                put(usb(4), RearBy(3., 3.)),
                put(block((1, "RJ45", "1G"), "eth{n}"), RearBy(70., 3.)),
                bay(SLOT, RearBy(3., 110.)),
                bay(SLOT, RearBy(3., 132.)),
            ],
        ),
        ready(
            "blade-10u",
            "Blade chassis, 10U, six supplies",
            &Server,
            10,
            &[
                put(named("CMC 1", mgmt("CMC 1")), RearBy(3., 3.)),
                put(named("CMC 2", mgmt("CMC 2")), RearBy(60., 3.)),
                put(named("I/O module A1", uplinks(4, "SFP28", "25G", "A1/{n}")), RearBy(3., 40.)),
                put(named("I/O module A2", uplinks(4, "SFP28", "25G", "A2/{n}")), RearBy(3., 85.)),
                put(named("I/O module B1", uplinks(4, "QSFP28", "100G", "B1/{n}")), RearBy(3., 130.)),
                put(named("I/O module B2", uplinks(4, "QSFP28", "100G", "B2/{n}")), RearBy(3., 175.)),
                put(FANS, RearBy(180., 3.)),
                put(FANS, RearBy(180., 90.)),
                put(FANS, RearBy(180., 180.)),
                put(psu("C20 inlet", 3000.), RearBy(3., 395.)),
                put(from(2, psu("C20 inlet", 3000.)), RearBy(92., 395.)),
                put(from(3, psu("C20 inlet", 3000.)), RearBy(181., 395.)),
                put(from(4, psu("C20 inlet", 3000.)), RearBy(3., 350.)),
                put(from(5, psu("C20 inlet", 3000.)), RearBy(92., 350.)),
                put(from(6, psu("C20 inlet", 3000.)), RearBy(181., 350.)),
            ],
        )
        .spare(Double),
        ready(
            "access-24",
            "Access switch, 24 RJ45 and 4 SFP+",
            &Switch,
            1,
            &[
                put(block((24, "RJ45", "1G"), "Gi1/0/{n}"), Front(91.)),
                put(block((4, "SFP+", "10G"), "Te1/1/{n}"), FrontEnd),
                put(CONSOLE, Rear),
                put(built_in("C14 inlet"), Rear),
            ],
        ),
        ready(
            "access-48",
            "Access switch, 48 RJ45 and 4 SFP+",
            &Switch,
            1,
            &[
                put(block((48, "RJ45", "1G"), "Gi1/0/{n}"), FULL),
                put(block((4, "SFP+", "10G"), "Te1/1/{n}"), FrontEnd),
                put(CONSOLE, Rear),
                put(built_in("C14 inlet"), Rear),
            ],
        ),
        ready(
            "stack-48",
            "Stacking switch, 48 RJ45 and 4 SFP+",
            &Switch,
            1,
            &[
                put(block((48, "RJ45", "1G"), "Gi1/0/{n}"), FULL),
                put(block((4, "SFP+", "10G"), "Te1/1/{n}"), FrontEnd),
                put(mgmt("Mgmt"), Rear),
                put(CONSOLE, Rear),
                put(stacking("Stacking"), Rear),
                put(psu("C14 inlet", 715.), Rear),
                put(from(2, psu("C14 inlet", 715.)), Rear),
            ],
        )
        .spare(One),
        ready(
            "leaf",
            "Leaf switch, 48 SFP28 and 8 QSFP28",
            &Switch,
            1,
            &[
                put(block((48, "SFP28", "25G"), "Twe1/0/{n}"), Front(28.)),
                put(from(49, block((8, "QSFP28", "100G"), "Hu1/0/{n}")), FrontEnd),
                put(mgmt("Mgmt"), Rear),
                put(CONSOLE, Rear),
                put(usb(1), Rear),
                put(psu("C14 inlet", 500.), Rear),
                put(from(2, psu("C14 inlet", 500.)), Rear),
            ],
        )
        .spare(One),
        ready(
            "spine",
            "Spine switch, 32 QSFP28",
            &Switch,
            1,
            &[
                put(block((32, "QSFP28", "100G"), "Hu1/0/{n}"), Front(100.)),
                put(mgmt("Mgmt"), Rear),
                put(CONSOLE, Rear),
                put(usb(1), Rear),
                put(psu("C14 inlet", 1100.), Rear),
                put(from(2, psu("C14 inlet", 1100.)), Rear),
            ],
        )
        .spare(One),
        ready(
            "san",
            "Storage switch, 24 Fibre Channel",
            &Switch,
            1,
            &[
                put(block((24, "32GFC SFP28", "32G"), "fc1/{n}"), Front(120.)),
                put(mgmt("Mgmt"), Front(74.)),
                put(CONSOLE, Rear),
                put(psu("C14 inlet", 250.), Rear),
                put(from(2, psu("C14 inlet", 250.)), Rear),
            ],
        )
        .spare(One),
        ready(
            "firewall",
            "Firewall, 8 RJ45 and 4 SFP+",
            &Firewall,
            1,
            &[
                put(mgmt("Mgmt"), Front(120.)),
                put(CONSOLE, Front(150.)),
                put(usb(1), Front(180.)),
                put(block((8, "RJ45", "1G"), "port{n}"), Front(214.)),
                put(from(9, block((4, "SFP+", "10G"), "port{n}")), Front(340.)),
                put(built_in("C14 inlet"), Rear),
                put(from(2, built_in("C14 inlet")), Rear),
            ],
        )
        .spare(One),
        ready(
            "router",
            "Router, 4 RJ45 and 2 SFP+",
            &Router,
            1,
            &[
                put(mgmt("Mgmt"), Front(140.)),
                put(CONSOLE, Front(170.)),
                put(usb(1), Front(200.)),
                put(block((4, "RJ45", "1G"), "Gi0/0/{n}"), Front(240.)),
                put(block((2, "SFP+", "10G"), "Te0/1/{n}"), Front(320.)),
                put(built_in("C14 inlet"), Rear),
            ],
        ),
        ready(
            "nas",
            "NAS, 2U, two supplies",
            &Nas,
            2,
            &[
                put(block((4, "RJ45", "1G"), "LAN {n}"), RearBy(3., 60.)),
                put(card(2, "SFP+", "10G", "eth{n}"), RearBy(3., 3.)),
                put(usb(2), RearBy(80., 60.)),
                put(psu("C14 inlet", 500.), RearBy(394., 46.)),
                put(from(2, psu("C14 inlet", 500.)), RearBy(394., 3.)),
            ],
        )
        .spare(One),
        ready(
            "ups",
            "UPS, 2U, 8 C13 and 1 C19",
            &Ups,
            2,
            &[
                put(named("Input", built_in("C20 inlet")), RearBy(420., 4.)),
                rows(put(block((8, "C13 outlet", ""), "C13-{n}"), RearBy(120., 4.)), 2),
                put(block((1, "C19 outlet", ""), "C19-{n}"), RearBy(260., 4.)),
                put(named("Network card", mgmt("Network")), RearBy(3., 4.)),
                put(usb(1), RearBy(3., 40.)),
                put(SERIAL, RearBy(36., 40.)),
            ],
        ),
        ready(
            "pdu",
            "Power strip, 1U, 8 C13",
            &Ups,
            1,
            &[
                rows(put(block((8, "C13 outlet", ""), "C13-{n}"), Front(120.)), 1),
                put(named("Input", built_in("C20 inlet")), Rear),
            ],
        ),
        ready(
            "patch-24",
            "Patch panel, 24 RJ45, wired to the back",
            &PatchPanel,
            1,
            &[
                rows(put(block((24, "RJ45", ""), "{n}"), Front(40.)), 1),
                rows(put(block((24, "RJ45", ""), "{n}r"), Rear), 1),
            ],
        ),
        ready(
            "fibre-24",
            "Fibre panel, 24 LC, wired to the back",
            &PatchPanel,
            1,
            &[
                rows(put(block((24, "LC", ""), "LC{n}"), Front(40.)), 1),
                rows(put(block((24, "LC", ""), "LC{n}r"), Rear), 1),
            ],
        ),
        ready(
            "converter",
            "Media converter, RJ45 to SFP",
            &MediaConverter,
            1,
            &[
                put(block((1, "RJ45", "1G"), "RJ45"), Front(120.)),
                put(block((1, "SFP", "1G"), "SFP"), Front(160.)),
                put(named("Power", built_in("DC inlet")), Rear),
            ],
        ),
        ready(
            "isp-box",
            "Provider's box, fibre in and 4 RJ45",
            &Modem,
            1,
            &[
                put(block((1, "SC single-mode", ""), "Fibre"), RearBy(60., 4.)),
                put(block((4, "RJ45", "1G"), "LAN {n}"), RearBy(110., 4.)),
                put(named("Phone", block((2, "RJ11", ""), "Phone {n}")), RearBy(190., 4.)),
                put(named("Power", built_in("DC inlet")), RearBy(260., 4.)),
            ],
        ),
        // Cisco Catalyst 9300 Series data sheet nb-06-cat9300-ser-data-sheet: 24 or 48 ports, a
        // network module that is an option, RJ45 management and console, and two bays for
        // supplies, of which one comes filled, with 350 or 715 W. Two StackWise-480 ports:
        // Meraki, "Catalyst 9300 Installation Guide". Its USB ports are left out: the sources do
        // not say on which side each is.
        model(
            "9300-24T",
            &Switch,
            1,
            &[
                put(block((24, "RJ45", "1G"), "Gi1/0/{n}"), Front(91.)),
                bay(uplinks(0, "", "", ""), FrontEnd),
                put(mgmt("Gi0/0"), Rear),
                put(CONSOLE, Rear),
                put(stacking("StackWise-480"), Rear),
                put(psu("Power inlet", 350.), Rear),
                bay(from(2, psu("", 0.)), Rear),
            ],
        ),
        model(
            "9300-48P",
            &Switch,
            1,
            &[
                put(block((48, "RJ45", "1G"), "Gi1/0/{n}"), Front(18.)),
                bay(uplinks(0, "", "", ""), FrontEnd),
                put(mgmt("Gi0/0"), Rear),
                put(CONSOLE, Rear),
                put(stacking("StackWise-480"), Rear),
                put(psu("Power inlet", 715.), Rear),
                bay(from(2, psu("", 0.)), Rear),
            ],
        ),
        // Cisco Nexus 9300-FX2 Series data sheet c78-742282: 36 QSFP28, two management ports, one
        // RJ45 and one SFP+, a serial console, USB, and two supplies of 750 or 1100 W, N+1.
        model(
            "9336C-FX2",
            &Switch,
            1,
            &[
                put(block((36, "QSFP28", "100G"), "Eth1/{n}"), Front(74.)),
                put(mgmt("mgmt0"), Rear),
                put(
                    named("Mgmt SFP+", part("", "", PartWord::Management, "", (1, "SFP+", ""), "mgmt0 SFP+")),
                    Rear,
                ),
                put(CONSOLE, Rear),
                put(usb(1), Rear),
                put(psu("Power inlet", 1100.), Rear),
                put(from(2, psu("Power inlet", 1100.)), Rear),
            ],
        )
        .spare(One),
        // Juniper MX204 Hardware Guide (documentation/us/en/hardware/mx204/mx204.pdf): four
        // rate-selectable QSFP28 and eight SFP+ ports, management, console and USB in front, two
        // supplies of 650 W, 1+1. Its ports for clocks are left out.
        model(
            "MX204",
            &Router,
            1,
            &[
                put(from(0, block((4, "QSFP28", "100G"), "et-0/0/{n}")), Front(200.)),
                put(from(0, block((8, "SFP+", "10G"), "xe-0/1/{n}")), Front(290.)),
                put(mgmt("fxp0"), Front(100.)),
                put(CONSOLE, Front(130.)),
                put(usb(1), Front(160.)),
                put(psu("Power inlet", 650.), Rear),
                put(from(2, psu("Power inlet", 650.)), Rear),
            ],
        )
        .spare(One),
        // Dell PowerEdge R650 Spec Sheet and Technical Guide: two 1 GbE RJ45 ports on the board, a
        // management port of its own, USB 2.0 and 3.0 at the back, one OCP 3.0 card, up to three
        // slots, and up to two supplies, 1+1.
        model(
            "R650",
            &Server,
            1,
            &[
                put(mgmt("iDRAC"), Rear),
                put(usb(2), Rear),
                put(block((2, "RJ45", "1G"), "eno{n}"), Rear),
                bay(named("OCP card", SLOT), Rear),
                bay(SLOT, Rear),
                put(psu("Power inlet", 0.), RearBy(2., 3.)),
                put(from(2, psu("Power inlet", 0.)), Rear),
            ],
        )
        .spare(One),
        // Fortinet FortiGate 100F Series data sheet, page "Hardware": 12 RJ45, two WAN, one DMZ, one MGMT and two
        // HA ports, four pairs shared by RJ45 and SFP, four SFP, two SFP+, console, USB and two
        // built-in supplies.
        model(
            "FG-100F",
            &Firewall,
            1,
            &[
                put(usb(1), Front(20.)),
                put(CONSOLE, Front(48.)),
                put(mgmt("mgmt"), Front(76.)),
                put(named("DMZ", block((1, "RJ45", "1G"), "dmz")), Front(104.)),
                put(named("WAN", block((2, "RJ45", "1G"), "wan{n}")), Front(132.)),
                put(named("HA", block((2, "RJ45", "1G"), "ha{n}")), Front(166.)),
                put(block((12, "RJ45", "1G"), "port{n}"), Front(200.)),
                put(named("Shared", from(17, block((4, "RJ45 SFP", "1G"), "port{n}"))), Front(296.)),
                put(from(13, block((4, "SFP", "1G"), "port{n}")), Front(334.)),
                put(named("FortiLink", block((2, "SFP+", "10G"), "x{n}")), Front(372.)),
                put(built_in("C14 inlet"), Rear),
                put(from(2, built_in("C14 inlet")), Rear),
            ],
        )
        .spare(One),
        // Ubiquiti, techspecs.ui.com, USW-Pro-48: 48 RJ45, four SFP+, one inlet for the mains. The
        // connector for a redundant supply is of its own kind and left out.
        model(
            "USW-Pro-48",
            &Switch,
            1,
            &[
                put(block((48, "RJ45", "1G"), "Port {n}"), FULL),
                put(from(49, block((4, "SFP+", "10G"), "Port {n}")), FrontEnd),
                put(built_in("C14 inlet"), Rear),
            ],
        ),
    ]
};

static BUILT: LazyLock<Vec<PortLayout>> = LazyLock::new(|| READY.iter().map(Ready::build).collect());

impl Ready {
    /// Its ports and parts, ready to be given to devices.
    pub fn layout(&'static self) -> &'static PortLayout {
        let at = READY.iter().position(|r| r.key == self.key).unwrap_or_default();
        &BUILT[at]
    }

    fn build(&self) -> PortLayout {
        let mut device = Device {
            ru_span: Some(self.span),
            redundancy: match self.spare {
                Spare::Unsaid => None,
                Spare::One => Some(Redundancy::OneSpare),
                Spare::Double => Some(Redundancy::Double),
            },
            ..Device::new(self.device_type.clone(), 0., 0., Id::from(""))
        };
        for piece in self.pieces {
            let (side, at) = match piece.at {
                Front(x) => (Side::Front, Some(Point { x, y: 0. })),
                FrontEnd => (Side::Front, Some(Point { x: 1e4, y: 0. })),
                Rear => (Side::Rear, None),
                RearBy(x, y) => (Side::Rear, Some(Point { x, y })),
            };
            let named = piece.part.kind != PartWord::Supply || !piece.part.name.is_empty();
            let spec = Spec {
                first: piece.part.first,
                rows: (piece.rows > 0).then_some(piece.rows),
                count: if piece.empty { 0 } else { piece.part.count },
                name: match named {
                    true => piece.part.name.to_owned(),
                    false => piece.part.pattern.replace("{n}", &piece.part.first.to_string()),
                },
                ..piece.part.spec(&device)
            };
            // A test sees to it that every one of them has room.
            let Ok(id) = parts::add(&mut device, &spec, side, at) else { continue };
            if let Some(part) = device.parts.iter_mut().find(|p| p.id == id && piece.empty) {
                part.empty = Some(true);
            }
        }
        if *self.device_type == DeviceType::PatchPanel {
            crate::trace::wire_panel(&mut device);
        }
        PortLayout::of(&device, self.label)
    }
}

/// The layouts for a device: that of its model first, then those of its type, then the rest.
pub fn for_device(device: &Device) -> Vec<&'static Ready> {
    let words = format!(
        "{} {}",
        device.vendor.as_deref().unwrap_or_default(),
        device.model.as_deref().unwrap_or_default()
    );
    let model = crate::models::find_model(&words).map(|m| m.name);
    let rank = |ready: &Ready| match ready.model {
        Some(name) if Some(name) == model => 0,
        None if *ready.device_type == device.device_type => 1,
        Some(_) if *ready.device_type == device.device_type => 2,
        None => 3,
        Some(_) => 4,
    };
    let mut out: Vec<&'static Ready> = READY.iter().collect();
    out.sort_by_key(|r| rank(r));
    out
}

/// A device that was drawn without ports, with those that one of its kind usually has. What
/// feeds it is left open, since nobody has said. `None` for one that has ports or parts, or
/// whose kind says too little.
pub fn with_usual_ports(device: &Device) -> Option<Device> {
    let passive = crate::gear::is_cable_manager(device) || device.device_type == DeviceType::Ups;
    if !device.interfaces.is_empty() || !device.parts.is_empty() || passive {
        return None;
    }
    let span = Slot::of(device).span;
    let mut out = device.clone();
    let named = for_device(device).into_iter().next().filter(|r| r.model.is_some());
    let like = READY
        .iter()
        .find(|r| r.model.is_none() && *r.device_type == device.device_type && r.span == span)
        .filter(|_| device.device_type != DeviceType::Generic);
    if let Some(ready) = named.or(like) {
        parts::dress(&mut out, ready.layout(), &HashSet::new());
        let supplies: HashSet<Id> =
            out.parts.iter().filter(|p| p.kind == PartKind::Supply).map(|p| p.id.clone()).collect();
        out.parts.retain(|p| !supplies.contains(&p.id));
        out.interfaces.retain(|p| p.part_id.as_ref().is_none_or(|id| !supplies.contains(id)));
        (out.redundancy, out.power_feed) = (device.redundancy.clone(), device.power_feed.clone());
        if !out.interfaces.is_empty() {
            return Some(out);
        }
    }
    let count = device.shown_look().map_or(0, |l| l.ports).clamp(2, 48);
    let spec =
        Spec { count, connector: "RJ45".into(), pattern: "Port {n}".into(), first: 1, ..Spec::default() };
    let mut out = device.clone();
    parts::add(&mut out, &spec, Side::Front, None).ok()?;
    Some(out)
}

/// The layout of a known model, by its name in [`crate::models::MODELS`].
pub fn of_model(name: &str) -> Option<&'static Ready> {
    READY.iter().find(|r| r.model == Some(name))
}

#[cfg(test)]
mod tests {
    use nexmap_engine::fit::{Connector, connector};

    use super::*;
    use crate::parts::{arrange, own_side};

    /// A device with a layout, as somebody would have it.
    fn device(ready: &'static Ready) -> Device {
        let layout = ready.layout();
        Device {
            ru_span: Some(ready.span),
            parts: layout.parts.clone(),
            interfaces: layout.interfaces.clone(),
            ..Device::new(ready.device_type.clone(), 0., 0., Id::from(""))
        }
    }

    #[test]
    fn every_layout_has_room_for_all_its_parts() {
        for ready in &READY {
            let built = device(ready);
            assert_eq!(built.parts.len(), ready.pieces.len(), "{}", ready.key);
            let wanted: usize = ready.pieces.iter().filter(|p| !p.empty).map(|p| p.part.count).sum();
            assert_eq!(built.interfaces.len(), wanted, "{}", ready.key);
            let mut placed = 0;
            for side in [Side::Front, Side::Rear] {
                let set = arrange(&built, side);
                assert!(set.loose.is_empty(), "{}", ready.key);
                placed += set.parts.len();
                // They stand where they were put, and are not pushed about by one another.
                for at in &set.parts {
                    assert!((at.rect.x - at.part.x.unwrap()).abs() < 0.2, "{} {:?}", ready.key, at.part);
                }
                let drawn = crate::faceplate::face(&built, side, crate::faceplate::Detail::Full);
                let own = built.interfaces.iter().filter(|p| own_side(&built, p) == side).count();
                assert_eq!(drawn.ports.len(), own, "{}", ready.key);
                assert!(drawn.ports.iter().all(|p| p.rect.width > 5.), "{}", ready.key);
            }
            assert_eq!(placed, built.parts.len());
            let mut names: Vec<&str> = built.interfaces.iter().map(|p| p.name.as_str()).collect();
            names.sort_unstable();
            let count = names.len();
            names.dedup();
            assert_eq!(names.len(), count, "{}: two ports have one name", ready.key);
            for port in &built.interfaces {
                assert_ne!(connector(&built, port), Connector::Unknown, "{} {}", ready.key, port.name);
            }
        }
    }

    #[test]
    fn every_part_on_offer_goes_in_a_server() {
        for part in &PARTS {
            let mut device =
                Device { ru_span: Some(2), ..Device::new(DeviceType::Server, 0., 0., Id::from("")) };
            add_ready(&mut device, part, Side::Rear, None).unwrap_or_else(|e| panic!("{}: {e}", part.key));
            add_ready(&mut device, part, Side::Rear, None).unwrap_or_else(|e| panic!("{}: {e}", part.key));
            assert_eq!(device.interfaces.len(), 2 * part.count);
            for port in &device.interfaces {
                assert_ne!(connector(&device, port), Connector::Unknown, "{}", part.key);
            }
            assert!(ready_part(part.key).is_some());
        }
    }

    #[test]
    fn layouts_of_models_are_for_models_we_know() {
        for ready in READY.iter().filter(|r| r.model.is_some()) {
            let model = crate::models::find_model(ready.key).unwrap_or_else(|| panic!("{}", ready.key));
            assert_eq!((Some(model.name), model.span), (ready.model, ready.span));
        }
        let named = Device {
            model: Some("Catalyst 9300-48P".into()),
            ..Device::new(DeviceType::Switch, 0., 0., Id::from(""))
        };
        assert_eq!(for_device(&named)[0].key, "9300-48P");
        assert_eq!(for_device(&named).len(), READY.len());
    }
}
