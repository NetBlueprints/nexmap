# Racks on a wall and in several rooms

One rack in the server room, a small one on the wall at reception, two more in the warehouse: show each where it is. On a Mac, press <kbd>Cmd</kbd> where this page says <kbd>Ctrl</kbd>.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/areas-dark.webp"><img src="images/areas-light.webp" alt="Four areas side by side, each with its name and colour: a floor rack in the comms room, and wall cabinets in the library, the science block and the sports hall, with dashed cables between them"></picture>

## Hang a rack on the wall

1. Choose the rack.
2. Under **Where it is**, choose **On a wall**. **On the floor** takes it back.
3. Type how high its lowest edge is under **Above the floor, mm**. Until you do, NexMap draws it at the usual height, with its top a little under 2 metres up.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/wall-dark.webp"><img src="images/wall-light.webp" alt="A floor rack in the server room beside a small cabinet on the reception wall. A line shows that it hangs 1,600 mm above the floor"></picture>

| Choice | What it is |
| --- | --- |
| **Fixed** | A cabinet screwed flat to the wall. Nobody can reach its rear. |
| **Swings out** | A cabinet on a hinge, so that the rear can be reached |
| **Open** | A bare frame |

Kinds for the wall have 4 to 18 units: see [Kinds of rack](rack-gear.md#kinds-of-rack). A floor rack that goes on the wall gets a depth that is usual there, as nothing 900 mm deep hangs on one. Change it under **Depth, mm**.

**The wall holds about** adds the weight of the gear to what an empty rack of that size usually weighs. Give the rack a **Weight cap** for its gear, from what its maker says and what the wall takes. The [suggestions](rack-checks.md) then say when there is too much in it. They also mention gear that is deeper than the cabinet, and gear on the rear of a cabinet that does not swing out.

A wall rack hangs at its height in every view, in 3D and on every drawing you export.

## Areas

An area is a room, or a part of one, where racks stand. It is the same thing as a [place](places.md), so the tree of places, **Colour by location**, labels and lists agree with it. You do not need to know about the tree to use areas.

### Make an area

1. Choose the pin beside the tabs. The command is **New area** (<kbd>Shift</kbd>+<kbd>G</kbd>).
2. Type a name, such as *Reception*. Pick a colour if you like.
3. Choose the racks to put in it, then **Make area**.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/areanew-dark.webp"><img src="images/areanew-light.webp" alt="The window New area, with a name, colours, the building it is in and the racks to put in it"></picture>

**Inside** says which site, building or floor it is in, if you have made any.

### Put racks in it

- Drag a rack by its name, or by its roof or base. A blue line shows where it will stand. Dropped before another rack, it stands before it.
- Or choose the area under **Where it is** in the rack's details. **New area...** is there too.

Racks without an area stand together at the end, under **No area yet**. If no rack has a place, there are no areas, and the row looks as it always did.

Rows are not areas of their own. Racks in two rows of one room are in one area.

### Work with an area

Click its name to see its details: what it holds, its racks, its cables to other areas, and a **Note** for the way there, who has the key and the hours. The note is that of the place.

| To | Do this |
| --- | --- |
| **Look at one area, or all** | Double-click its name, or press <kbd>G</kbd>. <kbd>Esc</kbd> goes back to all. |
| **Close or open an area** | The triangle before its name, or <kbd>T</kbd>. Closed, it shows its name and small outlines. |
| **Overview of all racks** | <kbd>O</kbd>. Each area is a card with its racks, space, power and weight. Click one to look at it alone. |
| Move it along the row | Drag it by its name, or use the arrows in its details |

<picture><source media="(prefers-color-scheme: dark)" srcset="images/areasoverview-dark.webp"><img src="images/areasoverview-light.webp" alt="An overview with a card for each of ten areas: its name, its building, small racks and how full it is"></picture>

Closing an area or looking at it alone changes only what you see, not the design. An area without racks shows until you close the project. It stays in [Places](places.md), and in the list under **Where it is**.

In 3D, areas are rooms side by side, with their names on the floor.

## Cables between areas

A cable to another area leaves one and enters the other, dashed in between. Each area says where its cables go: *2 to Science, Science block*.

NexMap cannot tell how far one room is from another. So it does not estimate the length of such a cable, and says **not known** until you type it. If you move a rack to another area, estimated lengths that no longer hold are taken out. Lengths you typed stay.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/areasbetween-dark.webp"><img src="images/areasbetween-light.webp" alt="The list Between areas: six cables, with the area, rack and port at both ends, and their lengths. One is not known"></picture>

| List | Command | What it holds |
| --- | --- | --- |
| **Areas** | Show the areas | Racks, units, power, weight, cables to other areas and the note |
| **Between areas** | Show the cables between areas | Every cable that leaves one area for another, with both ends and its length |

They are under **Schedules**. **This area** limits the other lists to the area of the rack.

## Print it

The [rack drawing](export.md#rack-drawing) and the install packet go area by area. A list of contents comes first, with the racks, space, power, weight and page of each area and the cables between them. Each area then has a page of its own with its racks as they stand, its note and its cables to others, and after it a page for each rack.

**Include** takes one area only, also for lists and [labels](rack-labels.md). **Export area** in its details does the same.

A wall rack on a page of its own hangs nearer the floor than in life, so that you can read it. A break in the line shows that, and the figure beside it is the true height.

## Examples to start from

| Name | What it shows |
| --- | --- |
| Small company, two rooms | A floor rack in the server room and a small one on the wall at reception |
| Office on two floors | One wall cabinet to a floor, joined by two cables up the riser |
| Shop with a back office | The main cabinet on the back office wall, and a small one under the tills |
| Warehouse and its office | An open frame on the office wall, and two cabinets among the shelves |
| School with four areas | A comms room and three wall cabinets, joined by fibre |

They are under **In several rooms** when you start a rack design, and under **Add a rack**.

## Next

- [Cable a rack](rack-cabling.md)
- [What to do next with a rack](rack-checks.md)
- [Places](places.md)
