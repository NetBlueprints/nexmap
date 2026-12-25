//! The words used in the app, in plain English.

pub struct Word {
    pub word: &'static str,
    pub meaning: &'static str,
}

const fn word(word: &'static str, meaning: &'static str) -> Word {
    Word { word, meaning }
}

pub static GLOSSARY: [Word; 58] = [
    word(
        "Access point",
        "A box that provides Wi-Fi. It connects wireless devices (phones, laptops) to the wired network. Often shortened to AP.",
    ),
    word(
        "AOC",
        "Active optical cable: a fibre cable with a module fixed to each end. For runs that are too long for a DAC.",
    ),
    word(
        "Bandwidth",
        "How much data a connection can carry at once, such as 1 Gbps (one gigabit per second).",
    ),
    word(
        "Blast radius",
        "Everything that goes down with a device or link when it fails. The stress test shows it on the diagram.",
    ),
    word(
        "Breakout cable",
        "A cable with one large plug at one end and four small ones at the other. It makes four ports of one.",
    ),
    word("CIDR", "The short way to write a range of addresses: 192.0.2.0/24. See subnet."),
    word("Connector", "The kind of socket a port has, such as RJ45, SFP+ or LC. It decides what goes in."),
    word(
        "Console port",
        "A port for setting up a device from right beside it. It looks like a network port on many devices, and is none.",
    ),
    word(
        "DAC",
        "Direct-attach cable: a short copper cable with the ends fixed on, from one SFP or QSFP port to another. The cheapest way over a few metres.",
    ),
    word(
        "Enforced rule",
        "A rule NexMap holds you to: an edit that would break it is taken back, and you are told which rule it was.",
    ),
    word(
        "Firewall",
        "A device that decides what traffic may pass between networks, such as between the internet and your office, to keep unwanted traffic out.",
    ),
    word(
        "Gateway",
        "The address devices send traffic to when it's meant for another network, usually the router. Each subnet needs a gateway inside its own address range.",
    ),
    word("Hot-swap", "A part that can be changed while the device runs, such as a power supply."),
    word(
        "Interface (port)",
        "One physical or virtual connection point on a device, like the numbered sockets on the front of a switch. A link can say which port it uses at each end.",
    ),
    word(
        "IP address",
        "A device's address on the network, such as 192.168.1.20. Like a street address, two devices on the same network must never share one. IPv4 addresses look like 10.0.0.1; the newer IPv6 ones look like 2001:db8::1.",
    ),
    word(
        "ISP",
        "Internet Service Provider: the company that connects you to the internet. In a diagram, it's where your network's way out begins.",
    ),
    word(
        "Layer",
        "A part of the drawing that can be shown, hidden or locked by itself, such as Wired and Wi-Fi.",
    ),
    word("Line card", "A board with ports that slides into a large switch or router."),
    word(
        "Link",
        "A connection between two devices: a cable, fibre or wireless connection. In NexMap, a line between two devices.",
    ),
    word(
        "Look",
        "One of the forms a type of device comes in, such as a dome among cameras. It changes how the device is drawn and nothing else.",
    ),
    word("Management address", "The IP address you use to set a device up and look after it."),
    word(
        "Media converter",
        "A small box that turns fibre into copper, or one kind of fibre into the other. It needs power of its own.",
    ),
    word("Modem", "The box that connects your home or office to your ISP's line (cable, fibre or DSL)."),
    word(
        "Module",
        "A small plug-in part that turns an SFP or QSFP port into one for a cable: copper, or one kind of fibre. Also called a transceiver or an optic.",
    ),
    word(
        "Multimode and single-mode",
        "The two kinds of glass in fibre cables. Multimode is for runs inside a building, and single-mode for kilometres. They do not mix.",
    ),
    word(
        "N+1 and N+N",
        "How many power supplies are spare. N+1 is one more than needed. N+N is twice as many, so that half can fail.",
    ),
    word("NAS", "Network-attached storage: a box full of disks that shares files over the network."),
    word(
        "Native VLAN",
        "The one VLAN a trunk carries without a number on its traffic. Both ends have to agree on it.",
    ),
    word("NexText", "A design written as lines of text: one device or link a line."),
    word(
        "Patch panel",
        "A row of sockets in a rack where building cables end, so short leads can join them to a switch.",
    ),
    word(
        "PDU",
        "Power distribution unit: a power strip built for racks, often with a rating (how much it can supply) and sometimes monitoring.",
    ),
    word(
        "Place",
        "A site, building, floor, room or row in the tree of places. Devices and racks can stand in one.",
    ),
    word(
        "Port channel",
        "Several links between the same two devices that work as one, for more speed and a backup. Also called LACP, a LAG or a bond.",
    ),
    word(
        "Power feed",
        "One of the separate supplies to a rack, usually called A and B. Gear with two power supplies takes one from each.",
    ),
    word(
        "QSFP",
        "A wide port for a module, with four lanes in it, for 40G and more. QSFP+, QSFP28, QSFP56 and QSFP-DD are ever faster.",
    ),
    word(
        "Rack",
        "A standard metal frame or cabinet, 19 inches wide, that holds network and server equipment stacked on shelves. Its height is measured in U.",
    ),
    word(
        "Redundancy",
        "Having a backup: a second link or device that takes over if the first fails, so one failure doesn't take the network down.",
    ),
    word(
        "Role",
        "What a device is for in your design, such as \"core switch\", \"access switch\", \"guest Wi-Fi\" or \"camera\". Roles let you write rules about groups of devices.",
    ),
    word(
        "Router",
        "A device that connects different networks together, and sends traffic between them, for example between your home network and the internet.",
    ),
    word(
        "Rule",
        "Something your design has to keep, said in plain words, such as \"every camera lives in CCTV\". NexMap checks it as you work.",
    ),
    word(
        "Safe copy",
        "A copy of a design without its names, addresses and other private details, to show to outsiders.",
    ),
    word(
        "SFP",
        "A port that is empty until a module goes in. SFP is for 1G, SFP+ for 10G, SFP28 for 25G and SFP56 for 50G.",
    ),
    word(
        "Single point of failure",
        "One device whose failure cuts others off from the network. NexMap finds these for you in the Health tab and with the stress test.",
    ),
    word(
        "Soundness",
        "A score from 0 to 100 for how well a design copes with a failure. The Health panel shows what lowers it.",
    ),
    word("Stacking", "Joining switches by a cable of their own at the back, so that they work as one."),
    word(
        "Starter configuration",
        "The settings a design implies for a switch, router or server, as text to finish by hand.",
    ),
    word("Storage adapter", "A card that joins a server to storage over Fibre Channel. Also called an HBA."),
    word(
        "Subnet",
        "A range of IP addresses that belong together, written like 192.168.1.0/24. The number after the slash says how big the range is: /24 means 256 addresses. Devices in the same subnet can talk directly; to reach another subnet they go through the gateway.",
    ),
    word(
        "Switch",
        "A device with many ports that connects the devices of one network together, passing traffic only to where it's meant to go.",
    ),
    word(
        "Trunk",
        "A link that carries several VLANs at once, typically between two switches. The opposite, an access link, carries just one VLAN to an ordinary device.",
    ),
    word(
        "U (rack unit)",
        "The standard height of rack equipment: 1U is 1.75 inches (4.45 cm). A 42U rack holds 42 of them.",
    ),
    word(
        "Unsaved work",
        "What you have changed since the last save. NexMap keeps it safe, and puts it back when you open the project again.",
    ),
    word(
        "Uplink",
        "A link from a device towards the rest of the network, such as from an access switch to a core switch.",
    ),
    word(
        "UPS",
        "Uninterruptible power supply: a battery that keeps equipment running through a power cut, at least long enough to shut down safely.",
    ),
    word(
        "Version",
        "The design as it was at an earlier moment, kept by NexMap or by you, to look at or bring back.",
    ),
    word(
        "View",
        "A saved zoom and position, with the layers that show. Views are the slides when you present.",
    ),
    word(
        "VLAN",
        "A virtual LAN: a way to split one physical network into separate ones, such as keeping guest Wi-Fi apart from office computers, without separate cables. Each VLAN has a number from 1 to 4094.",
    ),
    word("Zone", "A shape drawn behind devices to mark an area, such as a server room."),
];

#[cfg(test)]
mod tests {
    use super::GLOSSARY;

    #[test]
    fn words_are_in_order_and_explained() {
        assert!(GLOSSARY.windows(2).all(|w| w[0].word.to_lowercase() < w[1].word.to_lowercase()));
        assert!(GLOSSARY.iter().all(|w| w.meaning.len() > 20 && w.meaning.ends_with('.')));
    }
}
