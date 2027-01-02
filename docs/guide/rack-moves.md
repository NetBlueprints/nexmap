# Move a cable to another port

Tidy a rack on the screen before anybody pulls a cable. NexMap keeps the note of the port with the cable, and asks when something would end up in another VLAN.

[<picture><source media="(prefers-color-scheme: dark)" srcset="images/film-a-rack-put-in-order-dark.webp"><img src="images/film-a-rack-put-in-order-light.webp" alt="Film, no sound: two cables change places with their VLANs, all cables get numbers, and the list of materials says what is left to order"></picture>](https://nexmap.xyz/docs/desktop/rack-moves/#film-a-rack-put-in-order)

## Move one end

1. Drag the end out of its port to another. Or click the cable, choose **Move** beside an end, and click the port.
2. The note of the old port, such as "Till 1", goes to the new port. If that has a note of its own, both stay where they are, and the message offers to bring yours.
3. The link on the diagram goes along, to another device too, with its name and VLANs. A link without a port stays without one. If the other device is not on the diagram yet, the link waits, and [Add rack gear to the diagram](rack-designer.md#put-rack-gear-on-the-diagram) moves it.
4. <kbd>Ctrl</kbd>+<kbd>Z</kbd> takes the move back, with the note and the link.

NexMap estimates the length again. If you typed the length yourself, it stays, and you are told to check it.

## The port is in use

Let the cable go on a port that has one, and you choose what becomes of the other:

<picture><source media="(prefers-color-scheme: dark)" srcset="images/portinuse-dark.webp"><img src="images/portinuse-light.webp" alt="A card beside a switch says that port 3 has a cable to Phone 3. It offers to swap the two, to move Phone 3 to another port, or to cancel"></picture>

- **Swap the two**: each goes where the other was.
- **Move Phone 3 to...** lists the free ports of the same device. Those in its VLAN are on top, then those whose VLAN is not known. Yours then takes its place.
- **Cancel** changes nothing.

Either is one step to undo. If three cables have to go round, swap twice.

This is for a cable that is there already. A new one goes to a free port.

## Another VLAN

A VLAN is a network of its own on the switch. Move a phone to a port that is in another one, and it may no longer reach the phone system. NexMap says so at once:

<picture><source media="(prefers-color-scheme: dark)" srcset="images/othervlan-dark.webp"><img src="images/othervlan-light.webp" alt="A card says that Phone 3 is in VLAN 20 Voice and its new port is in VLAN 10 Staff. It offers to take VLAN 20 along, to choose another port, or to say that it is meant to change"></picture>

| Choose | What happens |
| --- | --- |
| **Take VLAN 20 along** | The new port gets the VLANs of the old one. The card says what they replace. |
| **Choose another port** | The move is taken back, and the end is in your hand again |
| **It is meant to change** | It is in the VLAN of the new port from now on |
| **Decide later, in Suggestions** | It stays open, also when you close the project |

A port can carry more than one VLAN: a phone with a computer behind it, or an access point with several networks. NexMap compares them all, and takes them all along. A port that carries more than is needed is fine.

If you have moved many, **8 cables end in another VLAN** stands among the [suggestions](rack-checks.md), and **Take all 8 along** sets them all. For a single one, click the cable: its details have the same choices.

> [!IMPORTANT]
> This changes your design, not the switch. Set the ports on the real switch too.

NexMap knows the VLANs from the [ports of a device](devices.md#ports), or from [what the switch prints](import-from-devices.md). If a port has none, the message says **Not known**. If other ports of that switch have one, it stays among the suggestions, where **Take the VLAN along** sets it. It asks about ports of switches, routers and firewalls, not of patch panels.

## Power and speed

The message or the card also warns you when

- a phone, an access point or a camera gets its power from the port (PoE, power over the network cable), and the new port gives none. NexMap goes by the port or the switch model. A new PoE switch from the gear library says it already.
- the new port is slower than the old one.

If the design does not say, you read **Not known: whether it gives power (PoE)**. Look at the switch then.

The same is said when you connect such a device with a new cable, and it stays in Suggestions, the install packet and the documentation until it is settled. Open **Suggestions** at the top right to settle it.

- **This switch gives PoE** writes it down for its copper ports. Ports that say something already keep it.
- **They have their own power supply** plugs the devices into a wall socket. For a strip, choose it under **Plugged into** in Lifelines.
- **Replace by a PoE switch** opens a list of switches, and the one that keeps the most is chosen. See [Replace gear](rack-designer.md#replace-gear).

You can also put a PoE injector between the two. For one port, use **Connector** in **Ports and parts** (<kbd>E</kbd>), or **Media** under **Ports** on the diagram. Write `RJ45 PoE` if it gives power or `RJ45 no PoE` if it does not.

If you type the watts of a device and the kind of PoE of its port, such as `RJ45 802.3af`, NexMap also tells you when it is too little.

## Notes and labels

- A cable has a **Note** of its own in its details, such as "Behind the ceiling". The note of its port stands below.
- Both are in the list of cables and in the [install packet](rack-handoff.md#drawings-to-print). The note of the port is on the [labels](rack-labels.md) too.
- **Find in the racks** (<kbd>/</kbd>) finds the till by the note of its port, and shows its cable.
- <kbd>F2</kbd> gives the chosen cable a label, and the chosen device a name.
