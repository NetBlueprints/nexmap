# Glossary

The words NexMap and this guide use, in plain English. The same list is in the app: open **Help**, then **Glossary**, or press <kbd>Ctrl</kbd>+<kbd>K</kbd> (<kbd>Cmd</kbd>+<kbd>K</kbd> on a Mac) and type glossary. The search box there finds a word, and other words that mention it.

| Word | Meaning |
| --- | --- |
| **Access point** | A box that provides Wi-Fi. It connects wireless devices (phones, laptops) to the wired network. Often shortened to AP. |
| **AOC** | Active optical cable: a fibre cable with a module fixed to each end. For runs that are too long for a DAC. |
| **Bandwidth** | How much data a connection can carry at once, such as 1 Gbps (one gigabit per second). |
| **Blast radius** | Everything that goes down with a device or link when it fails. The stress test shows it on the diagram. |
| **Breakout cable** | A cable with one large plug at one end and four small ones at the other. It makes four ports of one. |
| **CIDR** | The short way to write a range of addresses: 192.0.2.0/24. See subnet. |
| **Connector** | The kind of socket a port has, such as RJ45, SFP+ or LC. It decides what goes in. |
| **Console port** | A port for setting up a device from right beside it. It looks like a network port on many devices, and is none. |
| **DAC** | Direct-attach cable: a short copper cable with the ends fixed on, from one SFP or QSFP port to another. The cheapest way over a few metres. |
| **Enforced rule** | A rule NexMap holds you to: an edit that would break it is taken back, and you are told which rule it was. |
| **Firewall** | A device that decides what traffic may pass between networks, such as between the internet and your office, to keep unwanted traffic out. |
| **Gateway** | The address devices send traffic to when it's meant for another network, usually the router. Each subnet needs a gateway inside its own address range. |
| **Hot-swap** | A part that can be changed while the device runs, such as a power supply. |
| **Interface (port)** | One physical or virtual connection point on a device, like the numbered sockets on the front of a switch. A link can say which port it uses at each end. |
| **IP address** | A device's address on the network, such as 192.168.1.20. Like a street address, two devices on the same network must never share one. IPv4 addresses look like 10.0.0.1; the newer IPv6 ones look like 2001:db8::1. |
| **ISP** | Internet Service Provider: the company that connects you to the internet. In a diagram, it's where your network's way out begins. |
| **Layer** | A part of the drawing that can be shown, hidden or locked by itself, such as Wired and Wi-Fi. |
| **Line card** | A board with ports that slides into a large switch or router. |
| **Link** | A connection between two devices: a cable, fibre or wireless connection. In NexMap, a line between two devices. |
| **Look** | One of the forms a type of device comes in, such as a dome among cameras. It changes how the device is drawn and nothing else. |
| **Management address** | The IP address you use to set a device up and look after it. |
| **Media converter** | A small box that turns fibre into copper, or one kind of fibre into the other. It needs power of its own. |
| **Modem** | The box that connects your home or office to your ISP's line (cable, fibre or DSL). |
| **Module** | A small plug-in part that turns an SFP or QSFP port into one for a cable: copper, or one kind of fibre. Also called a transceiver or an optic. |
| **Multimode and single-mode** | The two kinds of glass in fibre cables. Multimode is for runs inside a building, and single-mode for kilometres. They do not mix. |
| **N+1 and N+N** | How many power supplies are spare. N+1 is one more than needed. N+N is twice as many, so that half can fail. |
| **NAS** | Network-attached storage: a box full of disks that shares files over the network. |
| **Native VLAN** | The one VLAN a trunk carries without a number on its traffic. Both ends have to agree on it. |
| **NexText** | A design written as lines of text: one device or link a line. |
| **Patch panel** | A row of sockets in a rack where building cables end, so short leads can join them to a switch. |
| **PDU** | Power distribution unit: a power strip built for racks, often with a rating (how much it can supply) and sometimes monitoring. |
| **Place** | A site, building, floor, room or row in the tree of places. Devices and racks can stand in one. |
| **Port channel** | Several links between the same two devices that work as one, for more speed and a backup. Also called LACP, a LAG or a bond. |
| **Power feed** | One of the separate supplies to a rack, usually called A and B. Gear with two power supplies takes one from each. |
| **QSFP** | A wide port for a module, with four lanes in it, for 40G and more. QSFP+, QSFP28, QSFP56 and QSFP-DD are ever faster. |
| **Rack** | A standard metal frame or cabinet, 19 inches wide, that holds network and server equipment stacked on shelves. Its height is measured in U. |
| **Redundancy** | Having a backup: a second link or device that takes over if the first fails, so one failure doesn't take the network down. |
| **Role** | What a device is for in your design, such as "core switch", "access switch", "guest Wi-Fi" or "camera". Roles let you write rules about groups of devices. |
| **Router** | A device that connects different networks together, and sends traffic between them, for example between your home network and the internet. |
| **Rule** | Something your design has to keep, said in plain words, such as "every camera lives in CCTV". NexMap checks it as you work. |
| **Safe copy** | A copy of a design without its names, addresses and other private details, to show to outsiders. |
| **SFP** | A port that is empty until a module goes in. SFP is for 1G, SFP+ for 10G, SFP28 for 25G and SFP56 for 50G. |
| **Single point of failure** | One device whose failure cuts others off from the network. NexMap finds these for you in the Health tab and with the stress test. |
| **Soundness** | A score from 0 to 100 for how well a design copes with a failure. The Health panel shows what lowers it. |
| **Stacking** | Joining switches by a cable of their own at the back, so that they work as one. |
| **Starter configuration** | The settings a design implies for a switch, router or server, as text to finish by hand. |
| **Storage adapter** | A card that joins a server to storage over Fibre Channel. Also called an HBA. |
| **Subnet** | A range of IP addresses that belong together, written like 192.168.1.0/24. The number after the slash says how big the range is: /24 means 256 addresses. Devices in the same subnet can talk directly; to reach another subnet they go through the gateway. |
| **Switch** | A device with many ports that connects the devices of one network together, passing traffic only to where it's meant to go. |
| **Trunk** | A link that carries several VLANs at once, typically between two switches. The opposite, an access link, carries just one VLAN to an ordinary device. |
| **U (rack unit)** | The standard height of rack equipment: 1U is 1.75 inches (4.45 cm). A 42U rack holds 42 of them. |
| **Unsaved work** | What you have changed since the last save. NexMap keeps it safe, and puts it back when you open the project again. |
| **Uplink** | A link from a device towards the rest of the network, such as from an access switch to a core switch. |
| **UPS** | Uninterruptible power supply: a battery that keeps equipment running through a power cut, at least long enough to shut down safely. |
| **Version** | The design as it was at an earlier moment, kept by NexMap or by you, to look at or bring back. |
| **View** | A saved zoom and position, with the layers that show. Views are the slides when you present. |
| **VLAN** | A virtual LAN: a way to split one physical network into separate ones, such as keeping guest Wi-Fi apart from office computers, without separate cables. Each VLAN has a number from 1 to 4094. |
| **Zone** | A shape drawn behind devices to mark an area, such as a server room. |

For the names of the things you can draw, see [Every type of device](device-types.md).
