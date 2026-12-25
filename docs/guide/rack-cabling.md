# Cable a rack

Cable port to port, as it will be in life. NexMap draws each cable along the cable managers, estimates its length and follows a run through patch panels.

## Cable two ports

1. Make sure cables show. <kbd>C</kbd> turns them on and off.
2. Drag from one port to another. In a row, that can be in another rack.
3. The cable gets a length and a colour.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/cable-dark.webp"><img src="images/cable-light.webp" alt="A cable being drawn from a switch port, with a line at the top that says to choose the port at the other end"></picture>

Ports in use have a lit ring. Point at a port to see what it is and whether it is free. While you hold a cable, ports it does not fit are faded. If you try one, NexMap says why, and what would work.

**Cable tool** (<kbd>W</kbd>) saves you from hitting small ports. While it is on, drag from one device to another, and each takes its first free port that fits.

## Cable many ports

After you connect two ports, NexMap offers the pair that follows: port 2 to port 2, then 3 to 3.

- **Connect** makes the next cable. **Continue the run of cables** is <kbd>.</kbd>
- **All 23** makes the rest at once. The number is how many more there are.

**Connect ports** (<kbd>P</kbd>) does it from lists. Pick a port on each side, a label and a colour. Search by device, port or rack. Then choose **Connect**, or **Connect all** for the pairs that follow.

**Patch from the diagram** makes a cable for every link you drew between devices in racks. It uses the ports that the links name, and otherwise free ones that fit each other. It shows you the list first, with the links it could not patch and why. New cables are labelled P-001 and up.

## What fits what

| Port | Takes a cable to |
| --- | --- |
| Power outlet | A power inlet of the same size: C13 to C14, C19 to C20. Never a network port or another outlet. |
| RJ45 | RJ45, or a port that takes an SFP module. Not fibre, and not QSFP. |
| SFP, SFP+, SFP28 | Fibre, RJ45, or another port for a module. |
| QSFP and larger | Fibre, or another port for a module. |
| Fibre, such as LC, SC or MPO | Any other fibre connector, or a port for a module. |
| Coax | Coax |
| Console, USB | Each other, and RJ45 |

NexMap goes by the port's [**Media**](devices.md#ports), then by its name, then by the device. So `PSU-A`, `Pwr1`, `AC in` and `C14` are power inlets, `C13-1` on a power strip is an outlet, and `Power management` is a network port. So if it takes a port for something else, fill in **Media**. If NexMap cannot tell what a port is, it lets you join it to anything.

Cables from older files that do not fit stay as they are. The [suggestions](rack-checks.md) list them, with a button to remove them.

## Patch panels

A patch panel's front port is wired to a rear port, where the building's cable ends. A run passes straight through.

- **Wire a patch panel front to back** pairs every free front port with a rear one, and adds rear ports that are missing. The button on the panel says **Wire front to back**.
- In the panel's list of ports, click **Not wired** to wire one port by hand.

## Change a cable

Click it. The details have its **Label**, **Length** and **Colour**, and say which cable managers it **Runs through**.

| To | Do this |
| --- | --- |
| Move one end | Drag it out of its port to another, or choose **Move** and click the port |
| Take it out | <kbd>Delete</kbd>, or **Delete cable** |

When you move an end, NexMap estimates the length again. If you typed the length yourself, it stays, and you are told to check it.

## Follow a run

Click a port that is in use. The whole run lights up, from one device to the other, through every panel. A line below says each step, how many cables there are and how long they are together.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/trace-dark.webp"><img src="images/trace-light.webp" alt="A run lit up from a switch through a patch panel, with each step in words"></picture>

In the diagram's inspector, **Where it leads** on a port says the same.

## Cable managers

Put a horizontal manager within three units of the gear, and cords go through it. A vertical one carries them up and down. If a manager holds more than it has room for, or a busy switch has none near, the [suggestions](rack-checks.md) say so.

## Lengths

**Estimate cable lengths** fills in every cable that has none, from where the gear sits. It allows for slack, and rounds up to lengths that are sold: 0.5, 1, 1.5, 2, 3, 5 metres and so on, or 1, 2, 3, 5, 7, 10 feet. It never changes a length you typed.

Lengths are in metres, or in feet where people use feet. **Cable lengths** in the [settings](settings.md#canvas) changes that. A length keeps its real size when you do: 10 ft becomes 3.05 m. You can also type the unit, such as `10 ft` or `3 m`, whichever you use.

A cable [between areas](rack-areas.md#cables-between-areas) gets no estimate: NexMap cannot tell how far apart two rooms are. Measure the way it takes, and type it.

A cable between racks that has no length is a finding, because it is the one most often ordered wrong.

## Colours

There are nine: blue, sky, green, yellow, orange, red, purple, grey and white. Give each kind of link its own, and let NexMap [write the legend](rack-handoff.md#notes-on-the-drawing).
