//! The words used in the app, in plain English.

pub struct Word {
    pub word: &'static str,
    pub meaning: &'static str,
}

const fn word(word: &'static str, meaning: &'static str) -> Word {
    Word { word, meaning }
}

pub static GLOSSARY: [Word; 31] = [
    word(
        "Access point",
        "A box that provides Wi-Fi. It connects wireless devices (phones, laptops) to the wired network. Often shortened to AP.",
    ),
    word(
        "Bandwidth",
        "How much data a connection can carry at once, such as 1 Gbps (one gigabit per second).",
    ),
    word(
        "Blast radius",
        "Everything that goes down with a device or link when it fails. The stress test shows it on the diagram.",
    ),
    word("CIDR", "The short way to write a range of addresses: 192.0.2.0/24. See subnet."),
    word(
        "Firewall",
        "A device that decides what traffic may pass between networks, such as between the internet and your office, to keep unwanted traffic out.",
    ),
    word(
        "Gateway",
        "The address devices send traffic to when it's meant for another network, usually the router. Each subnet needs a gateway inside its own address range.",
    ),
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
    word(
        "Link",
        "A connection between two devices: a cable, fibre or wireless connection. In NexMap, a line between two devices.",
    ),
    word("Management address", "The IP address you use to set a device up and look after it."),
    word("Modem", "The box that connects your home or office to your ISP's line (cable, fibre or DSL)."),
    word("NAS", "Network-attached storage: a box full of disks that shares files over the network."),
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
        "Power feed",
        "One of the separate supplies to a rack, usually called A and B. Gear with two power supplies takes one from each.",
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
        "Single point of failure",
        "One device or link whose failure would cut part of the network off. NexMap finds these for you in the Health tab and with the stress test.",
    ),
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
        "UPS",
        "Uninterruptible power supply: a battery that keeps equipment running through a power cut, at least long enough to shut down safely.",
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
