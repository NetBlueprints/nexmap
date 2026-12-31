//! What the tours say, and what they wait for.

use std::collections::HashMap;

use nexmap_model::{Device, DeviceType, Document, Id, Interface, Link, PortRef, Rack, Subnet, Vlan};
use nexmap_plan::templates;
use nexmap_rack::{
    Side as Face,
    cabling::{DEFAULT_COLOUR, connect},
    catalogue::{gear, rack_kind},
    gear::is_pdu,
    joining,
    parts::own_side,
    placement::mount_new,
    rooms,
};

use super::{Stands, Step, Tour, Try, run};
use crate::shell::Side;

const LIBRARY: &[&str] = &["library-switch", "library"];
const RACK_LIBRARY: &[&str] = &["rack-library", "rack-library-toggle"];

/// For the first design.
pub static DIAGRAM: Tour = Tour {
    key: "diagram",
    name: "Welcome to NexMap",
    side: Side::Diagram,
    sample: || sample(templates::build("home")),
    steps: &[
        Step {
            at: &["tour-device"],
            stands: Stands::Left,
            title: "Here is a network to begin with",
            text: "It is yours to change, and Undo takes anything back.",
            try_it: Some(Try {
                words: "Click this one to see all about it on the right.",
                if_full: None,
                done: |was, now| now.selected > 0 && was.selected == 0,
                act: run::choose_device,
                reply: "There it is, on the right: its name, its address and its ports.",
            }),
            ready: Some(run::choose_nothing),
            in_parts: false,
        },
        Step {
            at: LIBRARY,
            stands: Stands::Beside,
            title: "Add something",
            text: "Everything you can draw is in this list.",
            try_it: Some(Try {
                words: "Drag a switch onto the drawing.",
                if_full: None,
                done: |was, now| now.devices > was.devices,
                act: run::add_switch,
                reply: "Nicely placed.",
            }),
            ready: Some(run::open_library),
            in_parts: false,
        },
        Step {
            at: &["connect"],
            stands: Stands::Away,
            title: "Plug it in",
            text: "Links are drawn with this tool, or with the key C.",
            try_it: Some(Try {
                words: "Choose it, then drag from one device to another.",
                if_full: None,
                done: |was, now| now.links > was.links,
                act: run::link_devices,
                reply: "Connected.",
            }),
            ready: Some(run::leave_test),
            in_parts: false,
        },
        Step {
            at: &["issues"],
            stands: Stands::Beside,
            title: "NexMap checks while you draw",
            text: "What it finds is counted here, often with a button that puts it right.",
            try_it: Some(Try {
                words: "Click it. What it finds comes in a list there, and now there may be nothing.",
                if_full: None,
                done: |was, now| now.checks_open && !was.checks_open,
                act: run::open_checks,
                reply: "What it finds is listed here, and each line leads to what it is about.",
            }),
            ready: Some(run::close_checks),
            in_parts: false,
        },
        Step {
            at: &["test"],
            stands: Stands::Away,
            title: "Break something, safely",
            text: "A test shows who is cut off when a device fails.",
            try_it: Some(Try {
                words: "Choose Test, then click a device to switch it off.",
                if_full: None,
                done: |was, now| now.failed > was.failed,
                act: run::fail_device,
                reply: "Whatever turned red has lost its way out. Good to know beforehand.",
            }),
            ready: Some(run::close_checks),
            in_parts: false,
        },
        Step {
            at: &["more"],
            stands: Stands::Beside,
            title: "You know your way around",
            text: "Everything else is in here, or a few letters away with Search and commands, and so is this tour.",
            try_it: None,
            ready: Some(run::leave_test),
            in_parts: false,
        },
    ],
};

/// For the first time in the racks.
pub static RACKS: Tour = Tour {
    key: "racks",
    name: "Welcome to the racks",
    side: Side::Racks,
    sample: || sample(rooms::room("home-lab").map(|r| r.document(Default::default()))),
    steps: &[
        Step {
            at: &["tour-gear"],
            stands: Stands::Left,
            title: "This is a rack, seen from the front",
            text: "Gear can be dragged to another place, and it only goes where it fits.",
            try_it: Some(Try {
                words: "Click this one to see what it is.",
                if_full: None,
                done: |was, now| now.selected > 0 && was.selected == 0,
                act: run::choose_gear,
                reply: "What it is, its power and its ports are on the right.",
            }),
            ready: Some(run::choose_nothing),
            in_parts: false,
        },
        Step {
            at: RACK_LIBRARY,
            stands: Stands::Away,
            title: "Put something in",
            text: "The free places light up while you carry it.",
            try_it: Some(Try {
                words: "Drag something one unit high from this list into the rack.",
                if_full: Some(
                    "This rack is full. Add another with the plus over the drawing, and drag something in.",
                ),
                done: |was, now| now.racked > was.racked,
                act: run::mount_gear,
                reply: "It fits. The score may fall: it has no cable and no second feed yet. Both come next.",
            }),
            ready: Some(run::open_rack_library),
            in_parts: false,
        },
        Step {
            at: &["rack-cable-tool"],
            stands: Stands::Away,
            title: "Now the cables",
            text: "With this tool, or the key W, every port is a place to begin.",
            try_it: Some(Try {
                words: "Choose it, then drag from one port to another.",
                if_full: None,
                done: |was, now| now.cables > was.cables,
                act: run::cable_ports,
                reply: "Plugged in, with a length that reaches.",
            }),
            ready: None,
            in_parts: false,
        },
        Step {
            at: &["rack-side"],
            stands: Stands::Away,
            title: "Walk round to the back",
            text: "That is where the power supplies are, and most of the mess.",
            try_it: Some(Try {
                words: "Choose Rear, or press F.",
                if_full: None,
                done: |was, now| now.from_behind != was.from_behind,
                act: run::flip_rack,
                reply: "Much tidier than in real life.",
            }),
            ready: Some(run::drop_cable_tool),
            in_parts: false,
        },
        Step {
            at: &["rack-feeds"],
            stands: Stands::Away,
            title: "Pull the plug",
            text: "NexMap shows what goes dark when a power feed fails.",
            try_it: Some(Try {
                words: "Let feed A fail. Nothing real is harmed.",
                if_full: None,
                done: |was, now| now.feed_failed && !was.feed_failed,
                act: run::fail_feed,
                reply: "What went dark needs a second supply, or a second feed.",
            }),
            ready: Some(run::mend_feed),
            in_parts: false,
        },
        Step {
            at: &["rack-commands"],
            stands: Stands::Beside,
            title: "The rack is yours",
            text: "Everything else is in here, or a few letters away with Search and commands, and so is this tour.",
            try_it: None,
            ready: Some(run::mend_feed),
            in_parts: false,
        },
    ],
};

/// How to say what runs, and to see what stops.
const WHAT_RUNS: &[Step] = &[
    Step {
        at: &["tour-service", "plan-tools"],
        stands: Stands::Left,
        title: "Each frame is a machine",
        text: "In it stands what runs there, and below it what gives it power.",
        try_it: Some(Try {
            words: "Click this service to see what it needs.",
            if_full: None,
            done: |was, now| now.picked > 0 && was.picked == 0,
            act: run::choose_service,
            reply: "The lines lead to what it needs, and to who uses it.",
        }),
        ready: Some(run::choose_nothing_here),
        in_parts: false,
    },
    Step {
        at: &["plan-add"],
        stands: Stands::Beside,
        title: "Add what runs on yours",
        text: "Choose a machine first, and the service goes there.",
        try_it: Some(Try {
            words: "Press A, type two letters such as gr, and press Enter.",
            if_full: None,
            done: |was, now| now.services > was.services,
            act: run::add_service,
            reply: "Its usual ports and needs are suggested on the right. Keep what is true.",
        }),
        ready: Some(run::choose_machine),
        in_parts: false,
    },
    Step {
        at: &["plan-ask"],
        stands: Stands::Beside,
        title: "Ask what stops",
        text: "This is what all the writing down is for.",
        try_it: Some(Try {
            words: "Press this to see what stops without the server.",
            if_full: None,
            done: |was, now| now.asked && !was.asked,
            act: run::ask_what_stops,
            reply: "Red has stopped. Who notices, and what would help, is on the right.",
        }),
        ready: Some(run::choose_machine),
        in_parts: false,
    },
    Step {
        at: &["running-faces"],
        stands: Stands::Beside,
        title: "All of it on one sheet",
        text: "For whoever has never seen it: what hangs on what, where it runs, and what stops.",
        try_it: Some(Try {
            words: "Press Sheet.",
            if_full: None,
            done: |was, now| now.on_sheet && !was.on_sheet,
            act: run::go_to_sheet,
            reply: "It draws itself and stays up to date. Type in, above it, takes a whole list.",
        }),
        ready: Some(run::back_to_plan),
        in_parts: false,
    },
    Step {
        at: &["running-faces"],
        stands: Stands::Beside,
        title: "The same as rooms",
        text: "To show it to somebody who does not read plans.",
        try_it: Some(Try {
            words: "Press Rooms.",
            if_full: None,
            done: |was, now| now.in_rooms && !was.in_rooms,
            act: run::go_to_rooms,
            reply: "At the bottom right, let the cat find the power strip.",
        }),
        ready: Some(run::back_to_plan),
        in_parts: false,
    },
];

/// For the first time one says what runs on the machines.
pub static SERVICES: Tour = Tour {
    key: "services",
    name: "What runs on your machines",
    side: Side::Services,
    sample: home,
    steps: WHAT_RUNS,
};

fn home() -> Document {
    sample(Some(nexmap_running::examples::home()))
}

/// What came with 0.5.0.
pub static PORTS: Tour = Tour {
    key: "news-0.5.0",
    name: "New in 0.5.0",
    side: Side::Racks,
    sample: news_sample,
    steps: &[
        Step {
            at: &["tour-chosen"],
            stands: Stands::Away,
            title: "See what a device is made of",
            text: "This is a sample to play with, so nothing here touches your own designs.",
            try_it: Some(Try {
                words: "Press E to open the ports and parts of this server.",
                if_full: None,
                done: |was, now| now.parts_open && !was.parts_open,
                act: run::open_parts,
                reply: "Here are its front and its back.",
            }),
            ready: Some(run::choose_server),
            in_parts: false,
        },
        Step {
            at: &["parts-list", "parts-side"],
            stands: Stands::Left,
            title: "Build it like the real one",
            text: "Supplies, cards and ports go on the front and the back, and can be dragged about.",
            try_it: Some(Try {
                words: "Choose any part from this list.",
                if_full: None,
                done: |was, now| now.parts > was.parts,
                act: run::add_part,
                reply: "It is on the device at once, and Undo takes it off.",
            }),
            ready: Some(run::open_parts),
            in_parts: true,
        },
        Step {
            at: &["tour-port"],
            stands: Stands::Away,
            title: "Two ports that do not match",
            text: "The one in the ring takes a module, and a plain network cable does not go in by itself.",
            try_it: Some(Try {
                words: "Press W, then drag from it to a network port on another device.",
                if_full: None,
                done: |was, now| now.asking || now.cables > was.cables,
                act: run::join_unlike_ports,
                reply: "And here comes the question.",
            }),
            ready: Some(run::close_parts),
            in_parts: false,
        },
        Step {
            at: &["rack-question"],
            stands: Stands::Beside,
            title: "NexMap asks what goes in between",
            text: "What you choose is in the materials too, so nobody finds out on the day.",
            try_it: Some(Try {
                words: "Take the first answer, or another you like better.",
                if_full: None,
                done: |was, now| now.cables > was.cables && !now.asking,
                act: run::answer_question,
                reply: "Done, and the module is on the list of materials.",
            }),
            ready: Some(run::join_unlike_ports),
            in_parts: false,
        },
        Step {
            at: &["rack-kinds", "rack-kinds-open"],
            stands: Stands::Beside,
            title: "Every kind of cable looks like itself",
            text: "The key names those in view, and shows, dims or hides each.",
            try_it: Some(Try {
                words: "Press K to open it.",
                if_full: None,
                done: |was, now| now.key_open && !was.key_open,
                act: run::open_key,
                reply: "Press the eye beside a kind to dim it, or again to hide it.",
            }),
            ready: Some(run::close_key),
            in_parts: false,
        },
    ],
};

/// What came with 0.6.0.
pub static TASKS: Tour = Tour {
    key: "news-0.6.0",
    name: "New in 0.6.0",
    side: Side::Diagram,
    sample: tasks_sample,
    steps: &[
        Step {
            at: &["task-0", "finding-0"],
            stands: Stands::Beside,
            title: "Make a task of what NexMap finds",
            text: "This is a sample to play with, so nothing here touches your own designs.",
            try_it: Some(Try {
                words: "Choose Make a task beside the first line.",
                if_full: None,
                done: |was, now| now.tasks > was.tasks,
                act: run::make_task,
                reply: "It has its name already. The two devices it is about got a dot.",
            }),
            ready: Some(run::open_checks),
            in_parts: false,
        },
        Step {
            at: &["finding-0"],
            stands: Stands::Beside,
            title: "Put it right in the design",
            text: "There is no need to go back to the list and tick anything.",
            try_it: Some(Try {
                words: "Choose Resolve beside the first line.",
                if_full: None,
                done: |was, now| now.findings < was.findings,
                act: run::put_right,
                reply: "Wait a moment, and the task is ticked by itself. If the fault comes back, so does the task.",
            }),
            ready: Some(run::open_checks),
            in_parts: false,
        },
        Step {
            at: &["finding-0"],
            stands: Stands::Beside,
            title: "Several alike can be one task",
            text: "Right-click a line and choose one task for all like it. It counts down as you go.",
            try_it: None,
            ready: Some(run::open_checks),
            in_parts: false,
        },
        Step {
            at: &["tour-logo", "more"],
            stands: Stands::Left,
            title: "Put a logo on a project",
            text: "It stands beside the project's name, and on what you export.",
            try_it: Some(Try {
                words: "Choose Add a logo for one of yours, or Show me for one we made up.",
                if_full: None,
                done: |was, now| now.logo && !was.logo,
                act: run::give_logo,
                reply: "There it is, at the top as well. Labels and safe copies stay without it.",
            }),
            ready: Some(run::show_project),
            in_parts: false,
        },
    ],
};

/// What came with 0.7.0: what helps most, what the library says is next, the whole network on
/// one page, typed in as a list, and how much moves.
pub static MOTION: Tour = Tour {
    key: "news-0.7.0",
    name: "New in 0.7.0",
    side: Side::Diagram,
    sample: || sample(Some(crate::helps::sample())),
    steps: &[
        Step {
            at: &["what-helps"],
            stands: Stands::Beside,
            title: "One thing to add: which helps most?",
            text: "This is a sample to play with, so nothing here touches your own designs.",
            try_it: Some(Try {
                words: "Choose What helps most?",
                if_full: None,
                done: |was, now| now.helps_open && !was.helps_open,
                act: run::ask_what_helps,
                reply: "Best first. Point at a line to see it on the drawing, and Add it puts it in.",
            }),
            ready: Some(run::open_health),
            in_parts: false,
        },
        Step {
            at: &["to-library"],
            stands: Stands::Beside,
            title: "What now? The library says",
            text: "Behind this arrow, Next up has the few things most worth doing, each with the reason and one button. Not now puts one away until tomorrow.",
            try_it: None,
            ready: Some(run::close_checks),
            in_parts: false,
        },
        Step {
            at: &["running-faces"],
            stands: Stands::Beside,
            title: "Your whole network on one page",
            text: "This is Lifelines, for what runs on your machines and what stops when one fails.",
            try_it: Some(Try {
                words: "Press Sheet.",
                if_full: None,
                done: |was, now| now.on_sheet && !was.on_sheet,
                act: run::go_to_sheet,
                reply: "It draws itself. Print it for the door of the rack, or click anything on it.",
            }),
            ready: Some(run::open_lifelines),
            in_parts: false,
        },
        Step {
            at: &["sheet-more"],
            stands: Stands::Beside,
            title: "Type in what there is",
            text: "A line for each thing, further in for what hangs on it. A list from your notes does as well.",
            try_it: Some(Try {
                words: "Press Type in, and then Try the example.",
                if_full: None,
                done: |_, now| now.typed,
                act: run::open_typing,
                reply: "What you typed and did not add is there the next time.",
            }),
            ready: Some(run::go_to_sheet),
            in_parts: false,
        },
        Step {
            at: &["more"],
            stands: Stands::Left,
            title: "You see where things come from and go",
            text: "How much moves is up to you: Full, only fades with Subtle, or nothing at all with Off.",
            try_it: Some(Try {
                words: "Choose Show me to open the setting. The example beside it plays when you press it.",
                if_full: None,
                done: |_, now| now.settings_open,
                act: run::open_motion,
                reply: "It is under Settings, Sound and motion, whenever you want it.",
            }),
            ready: Some(run::back_to_diagram),
            in_parts: false,
        },
    ],
};

/// Where everything stands.
const ON_FLOORS: &[Step] = &[
    Step {
        at: &["tour-waiting"],
        stands: Stands::Away,
        title: "Put things where they are",
        text: "The floor is in the middle. At the left is what has no place on it yet.",
        try_it: Some(Try {
            words: "Drag one of these onto the plan.",
            if_full: None,
            done: |was, now| now.placed > was.placed,
            act: run::place_first,
            reply: "It stands there now. Double-click the plan to add something that is not in the list.",
        }),
        ready: Some(run::show_waiting),
        in_parts: false,
    },
    Step {
        at: &["tour-room-tool"],
        stands: Stands::Away,
        title: "Draw a room",
        text: "Its corners keep to those of other rooms, and its walls say how long they are.",
        try_it: Some(Try {
            words: "Choose Room, drag from one corner of a room to the other, and say which one it is.",
            if_full: None,
            done: |was, now| now.drawn > was.drawn,
            act: run::draw_room,
            reply: "Whatever belongs to it can be put there at once now, with P.",
        }),
        ready: Some(run::show_waiting),
        in_parts: false,
    },
    Step {
        at: &["tour-find"],
        stands: Stands::Left,
        title: "Find anything, on any floor",
        text: "By its name, its address, its serial number, or who works there.",
        try_it: Some(Try {
            words: "Click here, type pri for the printer, and press Enter.",
            if_full: None,
            done: |was, now| now.found && !was.found,
            act: run::find_printer,
            reply: "There it is. What is not placed yet is found too.",
        }),
        ready: Some(run::show_waiting),
        in_parts: false,
    },
    Step {
        at: &["tour-joined"],
        stands: Stands::Left,
        title: "See where a cable goes",
        text: "What you choose says what it is joined to, through every patch panel on the way.",
        try_it: Some(Try {
            words: "Click a line here to go to the other end.",
            if_full: None,
            done: |was, now| now.spot.is_some() && now.spot != was.spot && was.spot.is_some(),
            act: run::follow_cable,
            reply: "Here is the other end. Back to, at the right, returns to where you were.",
        }),
        ready: Some(run::show_joined),
        in_parts: false,
    },
    Step {
        at: &["tour-export"],
        stands: Stands::Beside,
        title: "Take it with you",
        text: "Export makes a page for each floor, with a scale bar and a count of what is there.",
        try_it: None,
        ready: Some(run::show_waiting),
        in_parts: false,
    },
    Step {
        at: &["tour-add"],
        stands: Stands::Left,
        title: "Now with your own building",
        text: "A PDF, a scan or a photo of a floor will do. Click two points, say how far they are apart, and everything has its size.",
        try_it: None,
        ready: Some(run::show_waiting),
        in_parts: false,
    },
];

/// For the first time on a floor.
pub static FLOORS: Tour = Tour {
    key: "floors",
    name: "Where everything stands",
    side: Side::Floors,
    sample: to_place,
    steps: ON_FLOORS,
};

/// What came with 0.8.0.
pub static NEWS: Tour =
    Tour { key: "news-0.8.0", name: "New in 0.8.0", side: Side::Floors, sample: to_place, steps: ON_FLOORS };

fn to_place() -> Document {
    sample(Some(nexmap_ground::samples::to_try()))
}

/// What came with 0.9.0: cables that move safely, what is left to order, and a table of services.
pub static MOVES: Tour = Tour {
    key: "news-0.9.0",
    name: "New in 0.9.0",
    side: Side::Racks,
    sample: moves_sample,
    steps: &[
        Step {
            at: &["tour-plug"],
            stands: Stands::Away,
            title: "Move a cable to a port in use",
            text: "This is a sample to play with, so nothing here touches your own designs.",
            try_it: Some(Try {
                words: "Drag the end in the ring to the port below it, which has a cable too.",
                if_full: None,
                done: |was, now| now.in_use && !was.in_use,
                act: run::move_to_used,
                reply: "Nothing has moved yet. First NexMap asks.",
            }),
            ready: Some(run::open_front),
            in_parts: false,
        },
        Step {
            at: &["rack-matter"],
            stands: Stands::Beside,
            title: "Swap the two, or send one elsewhere",
            text: "The free ports are listed, with those in the same VLAN on top.",
            try_it: Some(Try {
                words: "Choose Swap the two.",
                if_full: None,
                done: |was, now| now.plugs != was.plugs,
                act: run::swap_cables,
                reply: "Both went in one step, each with the note of its port.",
            }),
            ready: Some(run::move_to_used),
            in_parts: false,
        },
        Step {
            at: &["rack-matter"],
            stands: Stands::Beside,
            title: "It asks, so no phone falls silent",
            text: "Each cable is now on a port that is in another VLAN, where it may not reach what it needs.",
            try_it: Some(Try {
                words: "Take the VLANs along, or choose what you meant.",
                if_full: None,
                done: |was, now| was.other_vlan && !now.other_vlan,
                act: run::take_vlan_along,
                reply: "What you leave open waits in Suggestions. Set the real switch too.",
            }),
            ready: Some(run::ask_about_vlan),
            in_parts: false,
        },
        Step {
            at: &["rack-list", "rack-materials-bar"],
            stands: Stands::Away,
            title: "See what is left to order",
            text: "The materials know what your design needs. You say what you have.",
            try_it: Some(Try {
                words: "Click a cell under In stock, type a number and press Enter.",
                if_full: None,
                done: |was, now| now.in_stock > was.in_stock,
                act: run::fill_in_stock,
                reply: "To order counts it at once. Spares, notes and lines of your own go in here too.",
            }),
            ready: Some(run::open_materials),
            in_parts: false,
        },
        Step {
            at: &["plan-way-table"],
            stands: Stands::Beside,
            title: "Bring in the list you have",
            text: "This is Lifelines. A table from Excel will do: NexMap reads what runs where and what it needs, and asks where a name is not clear.",
            try_it: None,
            ready: Some(run::open_lifelines),
            in_parts: false,
        },
    ],
};

/// The tour of what the newest version brought.
pub static LATEST: &Tour = &MOVES;

/// Every tour there is.
pub fn all() -> [&'static Tour; 9] {
    [&DIAGRAM, &RACKS, &SERVICES, &FLOORS, &PORTS, &TASKS, &MOTION, &NEWS, &MOVES]
}

/// The tour of what a version brought, if it has one. Fixes in between change nothing, unless a
/// version brought enough of its own that a tour of older things would only puzzle.
pub fn for_version(version: &str) -> Option<&'static Tour> {
    if ["0.7.2", "0.7.3", "0.7.4"].contains(&version) {
        return None;
    }
    [("0.5.", &PORTS), ("0.6.", &TASKS), ("0.7.", &MOTION), ("0.8.", &NEWS), ("0.9.", &MOVES)]
        .into_iter()
        .find(|(its, _)| version.starts_with(its))
        .map(|(_, t)| t)
}

/// A small network where two switches have one address, and three things are not joined.
fn tasks_sample() -> Document {
    let mut document = Document::new(SAMPLE);
    let Some(layer) = document.layers.at(0).map(|l| l.id.clone()) else { return document };
    let mut add = |kind, name: &str, x, y, address: Option<&str>| {
        let mut device = Device::new(kind, x, y, layer.clone());
        (device.name, device.management_ip) = (name.into(), address.map(str::to_owned));
        let id = device.id.clone();
        document.devices.insert(device);
        id
    };
    use DeviceType::{Camera, Firewall, Switch};
    let firewall = add(Firewall, "FW-1", 240., 0., Some("10.10.0.1"));
    let core = add(Switch, "CORE-1", 240., 140., Some("10.10.0.2"));
    let one = add(Switch, "ACC-1", 100., 280., Some("10.10.0.11"));
    let two = add(Switch, "ACC-2", 380., 280., Some("10.10.0.11"));
    for (n, x) in [(1, 560.), (2, 700.), (3, 840.)] {
        add(Camera, &format!("CAM-{n}"), x, 280., None);
    }
    for (a, b) in [(&firewall, &core), (&core, &one), (&core, &two)] {
        document.links.insert(Link::new(a.clone(), b.clone(), layer.clone()));
    }
    // With this there is a free address to give.
    document.subnets.insert(Subnet { gateway: Some("10.10.0.1".into()), ..Subnet::new("10.10.0.0/24") });
    document
}

const SAMPLE: &str = "A sample to try";

fn sample(ready: Option<Document>) -> Document {
    let mut document = ready.unwrap_or_else(|| Document::new(SAMPLE));
    document.project.name = SAMPLE.into();
    document
}

/// A small rack with cables of several kinds, and ports that do not go together.
pub fn news_sample() -> Document {
    let mut document = Document::new(SAMPLE);
    let Some(kind) = rack_kind("std-24u-deep") else { return document };
    let rack = Rack { ru_height: 10, order: Some(0.), ..kind.rack("Sample rack") };
    let id = rack.id.clone();
    document.racks.insert(rack);
    let mut made: HashMap<&str, Id> = HashMap::new();
    for (ru, key, name) in [
        (10, "patch-24", "patch-01"),
        (9, "cable-mgr", "cm-01"),
        (8, "sw-24-up", "access-01"),
        (7, "sw-24-up", "access-02"),
        (6, "sw-24-sfp", "core-01"),
        (5, "firewall", "fw-01"),
        (3, "server-2u", "app-01"),
        (1, "ups-1u", "ups-01"),
    ] {
        let Some(gear) = gear(key) else { continue };
        if let Ok(device) = mount_new(&mut document, gear, id.as_str(), &gear.slot(ru, gear.span)) {
            document.devices.update(device.as_str(), |d| d.name = name.into());
            made.insert(name, device);
        }
    }
    let port = |document: &Document, (name, index): (&str, usize)| {
        let device = document.devices.get(made.get(name)?.as_str())?;
        Some(PortRef { device_id: device.id.clone(), iface_id: device.interfaces.get(index)?.id.clone() })
    };
    // Where glass runs, both ends have a module.
    for (name, index) in [("core-01", 2), ("access-02", 24)] {
        if let Some(at) = port(&document, (name, index)) {
            joining::set_module(&mut document, &at, Some("10gbase-sr"));
        }
    }
    for (a, b) in [
        (("patch-01", 0), ("access-01", 0)),
        (("patch-01", 1), ("access-01", 1)),
        (("patch-01", 2), ("access-01", 2)),
        (("patch-01", 3), ("access-01", 3)),
        (("fw-01", 1), ("access-01", 23)),
        (("access-01", 24), ("core-01", 0)),
        (("access-02", 24), ("core-01", 2)),
    ] {
        if let (Some(a), Some(b)) = (port(&document, a), port(&document, b)) {
            let _ = connect(&mut document, a, b, DEFAULT_COLOUR, Default::default());
        }
    }
    let all: Vec<Id> = document.rack_cables.ids().cloned().collect();
    joining::colour_by_kind(&mut document, &all, &joining::usual_colours());
    document
}

/// The same rack, where a till and a phone are on two ports in different VLANs.
fn moves_sample() -> Document {
    let mut document = news_sample();
    document.vlans.extend([Vlan::new(10, "Tills"), Vlan::new(20, "Voice")]);
    let switch = document.devices.iter().find(|d| d.name == "access-01").map(|d| d.id.clone());
    document.devices.update(switch.unwrap_or_default().as_str(), |d| {
        for (port, (vlan, note)) in d.interfaces.iter_mut().zip([
            (10, "Till 1"),
            (20, "Phone 3"),
            (10, "Till 2"),
            (20, "Phone 4"),
            (10, ""),
            (20, ""),
        ]) {
            (port.vlan, port.notes) = (Some(vlan), Some(note.to_owned()).filter(|n| !n.is_empty()));
        }
    });
    document
}

/// Two ports of one switch that both have a cable, and are in different VLANs.
pub fn ports_in_use(document: &Document) -> Option<(PortRef, PortRef)> {
    let used = nexmap_rack::cabling::used_ports(document);
    let switches = document.devices.iter().filter(|d| d.device_type == DeviceType::Switch);
    switches.filter(|d| d.rack_id.is_some()).find_map(|d| {
        let at = |p: &Interface| PortRef { device_id: d.id.clone(), iface_id: p.id.clone() };
        let mut ports = d.interfaces.iter().filter(|p| p.vlan.is_some() && used.contains(&at(p)));
        let first = ports.next()?;
        Some((at(first), at(ports.find(|p| p.vlan != first.vlan)?)))
    })
}

/// Two free ports on the front of different devices that take something in between, for the
/// person to join. The first is the one that takes a module.
pub fn unlike_ports(document: &Document) -> Option<(PortRef, PortRef)> {
    use nexmap_engine::fit::{Answer, Connector, connector};
    let used = nexmap_rack::cabling::used_ports(document);
    let mut cages = Vec::new();
    let mut plain = Vec::new();
    for device in document.devices.iter().filter(|d| d.rack_id.is_some() && !is_pdu(d)) {
        for port in device.interfaces.iter().filter(|p| own_side(device, p) == Face::Front) {
            let at = PortRef { device_id: device.id.clone(), iface_id: port.id.clone() };
            if used.contains(&at) {
                continue;
            }
            match connector(device, port) {
                Connector::Cage(_) => cages.push(at),
                Connector::Rj45 | Connector::Network { .. } => plain.push(at),
                _ => {}
            }
        }
    }
    cages.iter().find_map(|a| {
        let other = plain.iter().find(|b| {
            let needs =
                |answer| matches!(answer, Answer::Between(b) if b.case.is_needed() && !b.ways.is_empty());
            b.device_id != a.device_id && needs(joining::ask(document, a, b, Default::default()))
        });
        other.map(|b| (a.clone(), b.clone()))
    })
}
