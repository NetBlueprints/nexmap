# Ports and parts of a device

Compose a device as it is in life: its power supplies, cards and ports, where they sit on the front and the back, and how the ports are called. On a Mac, press <kbd>Option</kbd> where this page says <kbd>Alt</kbd>.

Gear from the library and in ready-made racks comes with a usual front and back. Change it when a design has to say which supply takes which feed, or which card a cable goes into.

[<picture><source media="(prefers-color-scheme: dark)" srcset="images/film-ports-and-cables-dark.webp"><img src="images/film-ports-and-cables-light.webp" alt="Film, no sound: a firewall gets its ports and a server a second power supply, then four cables are drawn and NexMap asks what goes in between"></picture>](https://nexmap.xyz/docs/desktop/rack-ports/#film-ports-and-cables)

## Open it

- In the rack designer, choose a device and press <kbd>E</kbd>, or run **Ports and parts of a device**.
- On the diagram, select a device and choose **Ports and parts** in the inspector, or run **Ports and parts of the device**.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/parts-dark.webp"><img src="images/parts-light.webp" alt="Ports and parts of a server: its front and back drawn to scale, with a power supply chosen on the back, and its watts and feed at the right"></picture>

The front and the back are drawn to scale. The right side has what you can add, and then the details of what you choose. **Done** closes the window. Every change counts at once and is one step to undo.

## Add parts

Press a part under **Parts**. It goes into the first free place, and brings its ports. For a phone, a camera and others that do not live in a rack, the list has only what such a device can have.

| Group | What there is |
| --- | --- |
| Power | Power supply, 750 W, hot-swap; Power supply, 1600 W, hot-swap; Power supply, 3000 W, C20 inlet; Power inlet, built in; Power supply, direct current |
| Network | Network card, 2× RJ45 1G; Network card, 4× RJ45 1G; Network card, 2× RJ45 10G; Network card, 2× SFP+; Network card, 4× SFP+; Network card, 2× SFP28; Network card, 2× QSFP28 |
| Storage | Storage adapter, 2× 16G Fibre Channel; Storage adapter, 2× 32G Fibre Channel |
| Management | Management port, iDRAC; Management port, iLO; Management port, XCC; Management port, IPMI; Management port |
| Console and USB | Console port, RJ45; Console port, USB; Serial port, DB9; USB, 2 ports |
| Switches | Stacking, 2 ports; Stacking, 2× StackWise-480; Uplink module, 4× SFP+; Uplink module, 8× SFP+; Uplink module, 2× QSFP28; Line card, 48× RJ45; Line card, 24× SFP+; Line card, 16× QSFP28 |
| Cooling | Fan tray |

**Add a block of ports** is for any other: say how many, in how many rows, the connector, the speed and the names.

If there is no room, NexMap says so and adds nothing.

## Change a part

Press a part to choose it. Press one of its ports to choose that port alone. <kbd>Esc</kbd> goes back to the part.

| To | Do this |
| --- | --- |
| Move it | Drag it, or hold <kbd>Alt</kbd> and press an arrow. Other parts are never pushed away. |
| Put it on the other side | Drag it onto the other face, or choose **Side** |
| Add or take away ports | Change **How many** |
| Name the ports | Type a pattern under **Port names**, such as `Gi1/0/{n}`. **From** is the first number. |
| Copy it | **Duplicate** (<kbd>Ctrl</kbd>+<kbd>D</kbd>). The names count on. |
| Move one port | Drag it along its row, onto another part, or to an empty spot to stand alone |
| Say what connector a port has | Choose the port, then **Connector** |
| Say what is plugged in | Choose the port, then **Module** |
| Take it out | **Take out** leaves an empty place with a blank over it. **Delete** (<kbd>Delete</kbd>) closes the gap. |

If something has a cable in it, NexMap says how many before it goes, and the cables go with it only when you say so.

A device whose ports are a plain list can be taken apart first. **Take apart into parts** makes a block of its network ports, and a part for each inlet, console and management port. The ports stay the same, with their cables, addresses and notes.

## Power supplies

A device has up to eight. For each you can say its **Watts**, its **Feed** and whether it is **Hot-swap**, which means that it can be changed while the device runs. A second supply goes on the other feed by itself.

**Spare supplies** says how many can fail:

| Choice | Meaning |
| --- | --- |
| **Auto** | Worked out from the draw and the watts of each |
| **None** | All of them are needed |
| **N+1** | One more than needed. Any one can fail. |
| **N+N** | Twice as many as needed. Half can fail, such as all on one feed. |

[Power](rack-power.md#gear-with-its-own-supplies) follows from this: each supply has a cord, takes its share, and is counted when a feed fails.

## Ready-made layouts

**Ready-made** has whole devices, those of the same type first. For a model that NexMap knows, its own layout comes first.

| Type | Layouts |
| --- | --- |
| Server | Server, 1U, one supply; Server, 1U, two supplies; Server, 2U, two supplies; Server, 4U, four supplies; Tower server or PC; Blade chassis, 10U, six supplies |
| Switch | Access switch, 24 RJ45 and 4 SFP+; Access switch, 48 RJ45 and 4 SFP+; Stacking switch, 48 RJ45 and 4 SFP+; Leaf switch, 48 SFP28 and 8 QSFP28; Spine switch, 32 QSFP28; Storage switch, 24 Fibre Channel |
| Others | Firewall, 8 RJ45 and 4 SFP+; Router, 4 RJ45 and 2 SFP+; NAS, 2U, two supplies; UPS, 2U, 8 C13 and 1 C19; Power strip, 1U, 8 C13; Patch panel, 24 RJ45, wired to the back; Fibre panel, 24 LC, wired to the back; Media converter, RJ45 to SFP; Provider's box, fibre in and 4 RJ45 |
| Models | 9300-24T, 9300-48P, 9336C-FX2, MX204, R650, FG-100F, USW-Pro-48 |

A layout takes the place of the ports and parts that are there. Ports with the same name stay the same ones, with their cables and addresses. A port with a cable is never taken away: if the layout does not have it, it stays beside the rest, and NexMap says how many did.

**Fill in from a known model** and **Hardware** in the inspector use the layout of a model too, for a device without ports.

> [!NOTE]
> The layouts of models follow the makers' public data sheets for the number and kind of ports. Where exactly a socket sits is drawn as it reads best. Makers and models are named only so that you can find them.

## Templates of your own

**Save as a template** keeps the ports and parts of this device under a name. It stands under **Templates**, in this design.

**Give it to other devices** puts them on many at once: choose all of this type at once, or tick devices. It is one step to undo.

## With the keyboard

<kbd>Tab</kbd> goes to the faces. The arrow keys go from part to part, <kbd>Enter</kbd> goes into a part's ports and <kbd>Esc</kbd> comes out. <kbd>Alt</kbd> and an arrow moves what is chosen. <kbd>Delete</kbd> deletes it.
