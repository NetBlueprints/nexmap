//! Whole sites: several racks, each in its area, joined by the cables that run between
//! the rooms. All names in them are invented.

use nexmap_model::LocationKind::{Building, Floor, Room};

use super::{Feed, STRIP_A, Spot, Stand, Template, Tier, at, on, patch, tie};

const DATA: &str = "#2563eb";
const UPLINK: &str = "#eab308";
const SERVER: &str = "#059669";
const EDGE: &str = "#ea580c";
const WIFI: &str = "#9333ea";

pub(super) const COMPANY: Template = Template {
    key: "site-company",
    tier: Tier::Office,
    label: "Small company, two rooms",
    hint: "A floor rack in the server room and a small one on the wall at reception",
    rack: "std-24u-deep",
    rack_name: "Main rack",
    dual_corded: false,
    area: Some(Spot {
        path: &[("Weir Lane office", Building), ("Server room", Room)],
        note: "Key in the safe at reception. Cooling alarm: extension 40.",
    }),
    items: &[
        at(24, "patch-24", "panel-a"),
        at(23, "cable-mgr", "cm-01"),
        at(22, "sw-24", "core-sw"),
        at(21, "firewall", "fw-01"),
        at(20, "wlc", "wifi-01"),
        at(16, "server-2u", "host-01"),
        at(14, "nas-2u", "backup-01"),
        at(1, "ups", "ups-01"),
        STRIP_A,
    ],
    also: &[Stand {
        spot: Spot {
            path: &[("Weir Lane office", Building), ("Reception", Room)],
            note: "Behind the front desk, to the left of the door. Staffed 08:00 to 18:00.",
        },
        rack: "wall-6u",
        rack_name: "Reception",
        items: &[
            at(6, "patch-12", "panel-r"),
            at(5, "cable-mgr", "cm-r"),
            at(4, "sw-8", "reception-sw"),
            at(1, "ups-1u", "ups-r"),
        ],
    }],
    cords: &[
        patch(("panel-a", 1), ("core-sw", 1), 14, DATA),
        patch(("panel-a", 23), ("core-sw", 23), 2, UPLINK),
        patch(("fw-01", 2), ("core-sw", 22), 1, EDGE),
        patch(("wifi-01", 1), ("core-sw", 21), 1, WIFI),
        patch(("host-01", 1), ("core-sw", 17), 2, SERVER),
        patch(("backup-01", 1), ("core-sw", 19), 2, SERVER),
        tie(("panel-a", 23), ("panel-r", 11), 2, 32., UPLINK),
        patch(("panel-r", 11), ("reception-sw", 7), 2, UPLINK),
        patch(("panel-r", 1), ("reception-sw", 1), 6, DATA),
    ],
};

pub(super) const TWO_FLOORS: Template = Template {
    key: "site-two-floors",
    tier: Tier::Office,
    label: "Office on two floors",
    hint: "One wall cabinet to a floor, joined by two cables up the riser",
    rack: "wall-12u",
    rack_name: "Ground floor",
    dual_corded: false,
    area: Some(Spot {
        path: &[("Quarry House", Building), ("Ground floor", Floor), ("Comms cupboard", Room)],
        note: "Under the stairs. The caretaker has the key, 07:30 to 16:00.",
    }),
    items: &[
        at(12, "patch-24", "panel-g"),
        at(11, "cable-mgr", "cm-g"),
        at(10, "sw-24", "sw-ground"),
        at(9, "firewall", "fw-01"),
        at(8, "wlc", "wifi-01"),
        at(6, "nas-1u", "files-01"),
        at(1, "ups-1u", "ups-g"),
        on(Feed::A, at(1, "pdu", "pdu-g")),
    ],
    also: &[Stand {
        spot: Spot {
            path: &[("Quarry House", Building), ("First floor", Floor), ("Print room", Room)],
            note: "Over the paper store. Always open.",
        },
        rack: "wall-9u",
        rack_name: "First floor",
        items: &[
            at(9, "patch-24", "panel-f"),
            at(8, "cable-mgr", "cm-f"),
            at(7, "sw-24", "sw-first"),
            at(1, "ups-1u", "ups-f"),
            on(Feed::A, at(1, "pdu", "pdu-f")),
        ],
    }],
    cords: &[
        patch(("panel-g", 1), ("sw-ground", 1), 16, DATA),
        patch(("panel-g", 23), ("sw-ground", 23), 2, UPLINK),
        patch(("fw-01", 2), ("sw-ground", 22), 1, EDGE),
        patch(("wifi-01", 1), ("sw-ground", 21), 1, WIFI),
        patch(("files-01", 1), ("sw-ground", 19), 2, SERVER),
        tie(("panel-g", 23), ("panel-f", 23), 2, 18., UPLINK),
        patch(("panel-f", 23), ("sw-first", 23), 2, UPLINK),
        patch(("panel-f", 1), ("sw-first", 1), 18, DATA),
    ],
};

pub(super) const SHOP: Template = Template {
    key: "site-shop",
    tier: Tier::Home,
    label: "Shop with a back office",
    hint: "The main cabinet on the back office wall, and a small one under the tills",
    rack: "wall-9u",
    rack_name: "Back office",
    dual_corded: false,
    area: Some(Spot {
        path: &[("Tern Street shop", Building), ("Back office", Room)],
        note: "Behind the door marked Private. Ask the duty manager for the key.",
    }),
    items: &[
        at(9, "patch-24", "panel-b"),
        at(8, "cable-mgr", "cm-b"),
        at(7, "sw-24", "shop-sw"),
        at(6, "firewall", "fw-01"),
        at(5, "cellular", "backup-line"),
        at(3, "recorder-1u", "cctv-01"),
        at(1, "ups-1u", "ups-b"),
        on(Feed::A, at(1, "pdu", "pdu-b")),
    ],
    also: &[Stand {
        spot: Spot {
            path: &[("Tern Street shop", Building), ("Shop floor", Room)],
            note: "Beside the tills. Work on it before 09:00 or after 18:30.",
        },
        rack: "wall-4u",
        rack_name: "Tills",
        items: &[at(4, "patch-12", "panel-t"), at(3, "sw-8", "till-sw"), at(1, "ups-1u", "ups-t")],
    }],
    cords: &[
        patch(("panel-b", 1), ("shop-sw", 1), 12, DATA),
        patch(("panel-b", 23), ("shop-sw", 23), 2, UPLINK),
        patch(("fw-01", 2), ("shop-sw", 22), 1, EDGE),
        patch(("backup-line", 1), ("fw-01", 3), 1, EDGE),
        patch(("cctv-01", 1), ("shop-sw", 21), 1, SERVER),
        tie(("panel-b", 23), ("panel-t", 11), 2, 24., UPLINK),
        patch(("panel-t", 11), ("till-sw", 7), 2, UPLINK),
        patch(("panel-t", 1), ("till-sw", 1), 4, DATA),
    ],
};

pub(super) const SCHOOL: Template = Template {
    key: "site-school",
    tier: Tier::Enterprise,
    label: "School with four areas",
    hint: "A comms room, and wall cabinets in the library, the science block and the sports hall",
    rack: "std-42u",
    rack_name: "Comms 1",
    dual_corded: false,
    area: Some(Spot {
        path: &[("Alder School", Building), ("Comms room", Room)],
        note: "Site office has the key. No work during exams.",
    }),
    items: &[
        at(42, "fibre", "fibre-1"),
        at(41, "patch-48", "panel-1"),
        at(39, "cable-mgr-2u", "cm-1"),
        at(37, "sw-core", "core-1"),
        at(35, "cable-mgr-2u", "cm-2"),
        at(34, "sw-48", "main-sw"),
        at(32, "firewall-2u", "fw-1"),
        at(30, "wlc", "wifi-1"),
        at(27, "server-2u", "host-1"),
        at(25, "server-2u", "host-2"),
        at(22, "nas-2u", "backup-1"),
        at(18, "pbx", "phones-1"),
        at(1, "ups-3u", "ups-1"),
        STRIP_A,
    ],
    also: &[
        Stand {
            spot: Spot {
                path: &[("Alder School", Building), ("Library", Room)],
                note: "Behind the issue desk.",
            },
            rack: "wall-12u",
            rack_name: "Library",
            items: &[
                at(12, "fibre-12", "fibre-l"),
                at(11, "patch-24", "panel-l"),
                at(10, "cable-mgr", "cm-l"),
                at(9, "sw-24-up", "library-sw"),
                at(1, "ups-1u", "ups-l"),
            ],
        },
        Stand {
            spot: Spot {
                path: &[("Alder School", Building), ("Science block", Room)],
                note: "Preparation room, over the sink. Wear eye protection.",
            },
            rack: "wall-15u",
            rack_name: "Science",
            items: &[
                at(15, "fibre-12", "fibre-s"),
                at(14, "patch-48", "panel-s"),
                at(12, "cable-mgr-2u", "cm-s"),
                at(11, "sw-48-up", "science-sw"),
                at(1, "ups-1u", "ups-s"),
            ],
        },
        Stand {
            spot: Spot {
                path: &[("Alder School", Building), ("Sports hall", Room)],
                note: "In the store room, 2 m up. Bring a ladder.",
            },
            rack: "wall-9u",
            rack_name: "Sports hall",
            items: &[
                at(9, "fibre-12", "fibre-h"),
                at(8, "patch-24", "panel-h"),
                at(6, "sw-24-up", "sports-sw"),
                at(7, "cable-mgr", "cm-h"),
                at(1, "ups-1u", "ups-h"),
            ],
        },
    ],
    cords: &[
        patch(("panel-1", 1), ("main-sw", 1), 22, DATA),
        patch(("main-sw", 45), ("core-1", 21), 2, UPLINK),
        patch(("fw-1", 2), ("main-sw", 44), 1, EDGE),
        patch(("wifi-1", 1), ("main-sw", 43), 1, WIFI),
        patch(("host-1", 1), ("main-sw", 37), 2, SERVER),
        patch(("host-2", 1), ("main-sw", 39), 2, SERVER),
        patch(("backup-1", 1), ("main-sw", 41), 2, SERVER),
        patch(("core-1", 1), ("fibre-1", 1), 6, UPLINK),
        tie(("fibre-1", 1), ("fibre-l", 1), 2, 65., UPLINK),
        tie(("fibre-1", 3), ("fibre-s", 1), 2, 140., UPLINK),
        tie(("fibre-1", 5), ("fibre-h", 1), 2, 210., UPLINK),
        patch(("fibre-l", 1), ("library-sw", 25), 2, UPLINK),
        patch(("fibre-s", 1), ("science-sw", 49), 2, UPLINK),
        patch(("fibre-h", 1), ("sports-sw", 25), 2, UPLINK),
        patch(("panel-l", 1), ("library-sw", 1), 16, DATA),
        patch(("panel-s", 1), ("science-sw", 1), 32, DATA),
        patch(("panel-h", 1), ("sports-sw", 1), 10, DATA),
    ],
};

pub(super) const WORKSHOP: Template = Template {
    key: "site-warehouse",
    tier: Tier::Office,
    label: "Warehouse and its office",
    hint: "An open frame on the office wall, and two cabinets out among the shelves",
    rack: "wall-open-12u",
    rack_name: "Office frame",
    dual_corded: false,
    area: Some(Spot {
        path: &[("Osprey Yard", Building), ("Dispatch office", Room)],
        note: "Upstairs, over the loading bay. Locked at night.",
    }),
    items: &[
        at(12, "patch-24", "panel-d"),
        at(11, "cable-mgr", "cm-d"),
        at(10, "sw-24", "dispatch-sw"),
        at(9, "firewall", "fw-01"),
        at(8, "wlc", "wifi-01"),
        at(6, "server-short", "stock-01"),
        at(1, "ups-1u", "ups-d"),
        on(Feed::A, at(1, "pdu", "pdu-d")),
    ],
    also: &[
        Stand {
            spot: Spot {
                path: &[("Osprey Yard", Building), ("Warehouse", Room)],
                note: "High-visibility vest and hard hat. Tell dispatch before you go in.",
            },
            rack: "wall-6u",
            rack_name: "Aisle 4",
            items: &[at(6, "patch-12", "panel-4"), at(5, "sw-8", "aisle-4-sw"), at(1, "ups-1u", "ups-4")],
        },
        Stand {
            spot: Spot { path: &[("Osprey Yard", Building), ("Warehouse", Room)], note: "" },
            rack: "wall-6u",
            rack_name: "Aisle 12",
            items: &[at(6, "patch-12", "panel-12"), at(5, "sw-8", "aisle-12-sw"), at(1, "ups-1u", "ups-12")],
        },
    ],
    cords: &[
        patch(("panel-d", 1), ("dispatch-sw", 1), 12, DATA),
        patch(("panel-d", 21), ("dispatch-sw", 21), 4, UPLINK),
        patch(("fw-01", 2), ("dispatch-sw", 20), 1, EDGE),
        patch(("wifi-01", 1), ("dispatch-sw", 19), 1, WIFI),
        patch(("stock-01", 1), ("dispatch-sw", 17), 2, SERVER),
        tie(("panel-d", 21), ("panel-4", 11), 2, 48., UPLINK),
        tie(("panel-d", 23), ("panel-12", 11), 2, 82., UPLINK),
        patch(("panel-4", 11), ("aisle-4-sw", 7), 2, UPLINK),
        patch(("panel-12", 11), ("aisle-12-sw", 7), 2, UPLINK),
        patch(("panel-4", 1), ("aisle-4-sw", 1), 5, WIFI),
        patch(("panel-12", 1), ("aisle-12-sw", 1), 5, WIFI),
    ],
};
