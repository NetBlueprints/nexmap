# Cable a rack

Cable port to port, as it will be in life. NexMap draws each cable along the cable managers, estimates its length and follows a run through patch panels.

## Cable two ports

1. Make sure cables show. <kbd>C</kbd> turns them on and off.
2. Drag from one port to another. In a row, that can be in another rack.
3. The cable gets a length and a colour.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/cable-dark.webp"><img src="images/cable-light.webp" alt="A cable being drawn from a switch port, with a line at the top that says to choose the port at the other end"></picture>

A lit ring marks a port in use. Point at a port for its details, or a cable for its kind, length, ends and modules. In a port you get its own cable first. Right-click there for **Delete cable** or **Choose** followed by the device name. Elsewhere you get the front cable. Drag a cable’s middle and NexMap tells you to drag from its port. Ports that do not fit fade, and NexMap says why if you try one.

**Cable tool** (<kbd>W</kbd>) saves you from hitting small ports. While it is on, drag from one device to another, and each takes its first free port that fits. A power cord takes the nearest free outlet, unless the [lists](rack-handoff.md) plan another one for it. Drag from a strip or a transfer switch to a device, or the other way.

### To something outside the racks

A phone, a camera or an access point hangs on a rack without standing in it. **Find in the racks** (<kbd>/</kbd>) finds those too, after the gear in the racks.

1. Press <kbd>/</kbd>, type its name and press <kbd>Enter</kbd>. Its details open.
2. Choose **Connect it to a port**. A cable begins at its first free port. If nobody gave it ports, it gets the usual ones of its kind.
3. Choose the port at the other end, such as one on the back of the patch panel.

It works the other way round too: with a cable in your hand, find the phone, and the button says **Connect it to** and the port you began at. Its details and the port in the rack name each other. No line is drawn for it, as the rack does not show where it stands. [Whereabouts](whereabouts.md) does.

## Cable many ports

After you connect two ports, NexMap offers the pair that follows: port 2 to port 2, then 3 to 3. For a device with two power supplies, the second one is offered an outlet on the other feed.

- **Connect** makes the next cable. **Continue the run of cables** is <kbd>.</kbd>
- **All 23** makes the rest at once. The number is how many more there are.

**Connect ports** (<kbd>P</kbd>) does it from lists. Pick a port on each side, a label and a colour. Search by device, port or rack. What stands outside the racks is at the end of the list. Then choose **Connect**, or **Connect all** for the pairs that follow.

**Patch from the diagram** makes a cable for every link you drew between devices in racks. It uses the ports that the links name, and otherwise free ones that fit each other. It shows you the list first, with the links it could not patch and why. New cables are labelled P-001 and up. If some take [something in between](#something-in-between), it asks once for all of them, and says how many there are.

## What fits what

| Port | Takes a cable to |
| --- | --- |
| Power outlet | A power inlet of the same size: C13 to C14, C19 to C20. Never a network port or another outlet. |
| RJ45 | RJ45. An SFP port or fibre with something in between. Not QSFP. |
| SFP, SFP+, SFP28, SFP56 | Another of them, with a cable whose ends are modules. RJ45, fibre and QSFP with something in between. For Fibre Channel, no RJ45. |
| QSFP and larger | Another of them. SFP and fibre with something in between. |
| Fibre, such as LC or SC | The same kind of glass, multimode or single-mode. For two connectors, a cord with both ends is taken. MPO and the other kind of glass take something in between. |
| Stacking | Stacking of the same family |
| Coax | The same connector. Two that differ take a lead with both plugs. |
| Console, USB | Each other, and RJ45, with a warning if that is a network port |

NexMap goes by **Connector** in **Ports and parts** ([**Media**](devices.md#ports) on the diagram), then the port name, then the device. `PSU-A`, `Pwr1`, `AC in` and `C14` are inlets, `C13-1` on a strip is an outlet, and `Power management` is a network port. Fill in the connector if NexMap guesses wrong. If NexMap cannot tell what a port is, it lets you join it to anything.

## Something in between

Some ports go together only with something between them. An SFP+ port is an empty cage: an RJ45 plug has nothing to go in until a copper module is there. When you join two such ports, NexMap asks **What goes in between?**, best answer first, with its limits:

<picture><source media="(prefers-color-scheme: dark)" srcset="images/between-dark.webp"><img src="images/between-light.webp" alt="A cable was let go on an RJ45 port. A small card says that the other end is an SFP28 port, and offers a copper module, a media converter, another port or to connect it as it is"></picture>

| Ports | What can go in between |
| --- | --- |
| SFP and RJ45 | A copper module, 1G or 10G. A media converter. Another port that fits. |
| SFP and SFP | A direct-attach cable (DAC) for short runs, an active optical cable (AOC), or fibre with a module at both ends |
| SFP or QSFP and fibre | The module for that glass |
| QSFP and SFP | A breakout cable, one plug to four, or a QSFP to SFP adapter |
| Fibre and RJ45 | A media converter |
| Multimode and single-mode fibre | A mode converter |
| MPO and LC | A fan-out cord |
| Two coax connectors that differ | A lead with both plugs |

Choose with the arrow keys and <kbd>Enter</kbd>, or click and choose **Connect**. Escape calls it off. Everything you choose is real: a module is in the port, a converter is a small device beside the gear that needs power, and all of it is in the [materials](rack-handoff.md#lists). **Another port** joins the free one that fits, instead of the one you tried.

- **Connect as it is** adds nothing. The cable is marked, and the [suggestions](rack-checks.md) go on naming it.
- **Do this from now on in this design, and do not ask** does the same for ports like these. With nothing selected, the rack's details list such choices under **Done without asking**. **Ask again** takes one back.

Between two SFP or QSFP ports nothing is missing yet, so the last answer is **Decide later**: NexMap takes it for the usual kind.

If you join many at once, there is one question, and the answer is for all of them.

A cable you have already says **Needs something in between** in its details, with the same answers. Opening an older design changes nothing in it. The suggestions only name such cables, and one press puts them right.

### What does not go together

Some pairs have no answer, and NexMap says why: a power outlet and a network port, RJ45 and a QSFP port, a 10 A outlet and the inlet of a 16 A device, stacking ports of two families.

Others go together by their plugs and still do not work, and NexMap warns you: a console or telephone port and a network port, a Fibre Channel port and a network one, or a port you named passive PoE and one that does not say PoE.

## Kinds of cable

Each kind has a form and a plug of its own, so that you can tell them apart on the screen, in 3D, on paper and without colour. The plug sits in its port, so you also see which ports are taken.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/kinds-dark.webp"><img src="images/kinds-light.webp" alt="The back of a rack with stacking cables, power cords, a console cable and others, each drawn differently, and the key that names them"></picture>

| Kind | How it is drawn |
| --- | --- |
| **Copper**: Cat 5e, Cat 6, Cat 6A, Cat 8 | Plain, with a plug that has a latch |
| **Fibre**: OM3, OM4, OM5, OS2 | Thin, with a dark line, and two small plugs side by side |
| **DAC** | Thick, with a light line, and long metal ends |
| **AOC** | Thin like fibre, with a dark line, and metal ends |
| **Breakout** | Two dark lines, and metal ends |
| **Stacking** | Wide, with a light line along each edge |
| **Power cord** | The thickest, with a block that says A or B for its [feed](rack-power.md) |
| **Console** | Dark dashes along it, and a plug with a latch |
| **Coax** | A light middle and round ends |
| **USB** | Thin, with a metal end |
| **Telephone** | Thin, with light dashes, and a plug with a latch |

NexMap works the kind out from the two ports. Choose another under **Kind** in the cable's details, or **Work it out from its ends** to go back.

### The key

**Key of the cables** (<kbd>K</kbd>) lists the kinds you see, with how many there are of each. Fibre in more than one colour has a line for each.

- Click a kind to show only that one. Click it again to show all.
- The eye beside it makes a kind faint, then hides it, then brings it back.
- **Colour by kind** draws every cable in the colour of its kind. The design does not change. **Show their own colours** goes back.

The lists under **Schedules** can be cut down to one kind too.

A cable from the front of one device to the back of another shows on both sides. It ends in a ring in the side channel, where it goes through.

Gear that you drew on the diagram has no ports of its own yet. The first cable to it gives it the usual ports of its kind, in the same step to undo. Change them in [Ports and parts](rack-ports.md) with <kbd>E</kbd>.

## Old cables that do not fit

Cables from older files that do not fit stay as they are. The [suggestions](rack-checks.md) list them, with a button to remove them.

## Patch panels

A patch panel is wired straight through from the start: behind each port in front there is one at the back, where the building's cable ends. A run passes from one to the other. From behind, a panel shows its rear ports, each behind its front one, so port 1 is on the right.

Each port takes one cable in front and one at the back. A cable from something outside the racks, such as a phone, goes to the back, whichever side you see. **Put it in front** changes that. Between gear in racks it goes to the side you choose, or to the other when that is taken.

A panel of a project from before NexMap 0.8 may not be wired. It stays as it is, and shows the bare ends of its jacks at the back.

- To wire it, choose it and click **Wire all 24 front to back** beside its ports. The message has the same button when a cable needs the back. The command is **Wire a patch panel front to back**.
- To wire one port to another, or to nothing, click what stands beside it in the panel's list of ports.

## Change a cable

Click it. The details have its **Label**, **Kind**, **Length**, **Note** and **Colour**, and **There already** for [what to order](rack-handoff.md). They say which cable managers it **Runs through**.

| To | Do this |
| --- | --- |
| [Move one end](rack-moves.md) | Drag it out of its port to another, free or in use, or choose **Move** and click the port |
| [Number many at once](rack-labels.md#number-the-cables) | **Change all** over the list of cables, then **Number them** |
| Take it out | <kbd>Delete</kbd>, or **Delete cable** |

## Follow a run

Click a port that is in use. The whole run lights up, from one device to the other, through every panel. A line below says each step, how many cables there are and how long they are together, and how many have no length yet.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/trace-dark.webp"><img src="images/trace-light.webp" alt="A run lit up from a phone through a patch panel to a switch, with each step in words"></picture>

In the diagram's inspector, **Where it leads** on a port says the same.

## Cable managers

Put a horizontal manager within three units of the gear, and cords go through it. A vertical one carries them up and down. Nearly aligned ports can join straight, through no manager, on the same face of a rack. This can happen on neighbouring units, with a shared manager above or below both, or up to three units apart with no manager near. If a manager holds more than it has room for, or a busy switch has none near, the [suggestions](rack-checks.md) say so.

## Lengths

**Estimate cable lengths** fills in every cable that has none. It measures the way from port to port as the cable is drawn in 3D. It allows 30 cm for slack, and rounds up to lengths that are sold: 0.5, 1, 1.5, 2, 3, 5 metres and so on, or 1, 2, 3, 5, 7, 10 feet. It never changes a length that is there already.

**Estimate many cable lengths anew** does that after you have moved things. It is also under **Change all** over the list of cables. You see every new length first, and those that somebody typed stay unless you tick them. For only some, <kbd>Ctrl</kbd>- or <kbd>Shift</kbd>-click them in the racks or list. The menu on the racks has **Estimate the lengths anew…**, **Number them…** and **Delete cables**.

Lengths are in metres, or in feet where people use feet. **Cable lengths** in the [settings](settings.md#canvas) changes that. A length keeps its real size when you do: 10 ft becomes 3.05 m. You can also type the unit, such as `10 ft` or `3 m`, whichever you use.

A cable [between rooms](rack-areas.md#cables-between-rooms) gets no estimate: NexMap cannot tell how far apart two rooms are. Measure the way it takes, and type it.

### How far a cable reaches

NexMap notes a cable that is longer than its kind allows at the speed of its ports:

| Kind | Reaches |
| --- | --- |
| Cat 5e, Cat 6, Cat 6A | 100 m. Cat 6 only 55 m at 10G, and Cat 5e is not made for 10G. |
| Cat 8 | 30 m at 25G and 40G |
| DAC | Usually 7 m at 10G and 40G, 5 m at 25G and 100G, 3 m at 50G, 200G and 400G, then [an AOC](rack-handoff.md#what-to-order) |
| Breakout | Usually 7 m for four of 10G, 5 m for four of 25G, 3 m for faster ones |
| AOC | Usually 100 m |
| OM3, OM4 | 300 m and 400 m at 10G, 70 m and 100 m at 100G |
| OS2 | 10 km. A module may allow less. |
| A 10G copper module | 30 m, over Cat 6A |
| USB, console | Usually 5 m and 15 m |

Where it says usually, no standard sets a limit: it is what makers sell, and yours may reach further. It is a note, and nothing is refused.

A cable between racks that has no length is a finding, because it is the one most often ordered wrong.

## Colours

A new cable gets the colour of its kind: blue for copper, aqua for multimode fibre, yellow for single-mode, and so on. Change these colours, or turn this off, under **Colour new cables by kind** in the [settings](settings.md#canvas). A colour you choose for a cable stays.

There are nine to choose from: blue, sky, green, yellow, orange, red, purple, grey and white. Let NexMap [write the legend](rack-handoff.md#notes-on-the-drawing).
