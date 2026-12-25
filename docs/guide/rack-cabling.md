# Cable a rack

Cable port to port, as it will be in life. NexMap draws each cable along the cable managers, estimates its length and follows a run through patch panels.

## Cable two ports

1. Make sure cables show. <kbd>C</kbd> turns them on and off.
2. Drag from one port to another. In a row, that can be in another rack.
3. The cable gets a length and a colour.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/cable-dark.webp"><img src="images/cable-light.webp" alt="A cable being drawn from a switch port, with a line at the top that says to choose the port at the other end"></picture>

Ports in use have a lit ring. Point at a port to see what it is and whether it is free. If two ports do not go together, such as a power outlet and a network port, NexMap says why.

**Cable tool** (<kbd>W</kbd>) saves you from hitting small ports. While it is on, drag from one device to another, and each takes its first free port.

## Cable many ports

After you connect two ports, NexMap offers the pair that follows: port 2 to port 2, then 3 to 3.

- **Connect** makes the next cable. **Continue the run of cables** is <kbd>.</kbd>
- **All 23** makes the rest at once. The number is how many more there are.

**Connect ports** (<kbd>P</kbd>) does it from lists. Pick a port on each side, a label and a colour. Search by device, port or rack. Then choose **Connect**, or **Connect all** for the pairs that follow.

**Patch from the diagram** makes a cable for every link you drew between devices in racks. It uses the ports that the links name, and shows you the list first. New cables are labelled P-001 and up.

## Patch panels

A patch panel's front port is wired to a rear port, where the building's cable ends. A run passes straight through.

- **Wire a patch panel front to back** pairs every free front port with a rear one, and adds rear ports that are missing. The button on the panel says **Wire front to back**.
- In the panel's list of ports, click **Not wired** to wire one port by hand.

## Change a cable

Click it. The details have its **Label**, **Length** in feet and **Colour**, and say which cable managers it **Runs through**.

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

**Estimate cable lengths** fills in every cable that has none, from where the gear sits. It allows for slack, and rounds up to lengths that are sold: 1, 2, 3, 5, 7, 10 feet and so on. It never changes a length you typed.

> [!NOTE]
> Cable lengths are in feet, whatever your computer's settings say. One foot is about 30 cm.

A cable between racks that has no length is a finding, because it is the one most often ordered wrong.

## Colours

There are nine: blue, sky, green, yellow, orange, red, purple, grey and white. Give each kind of link its own, and let NexMap [write the legend](rack-handoff.md#notes-on-the-drawing).
