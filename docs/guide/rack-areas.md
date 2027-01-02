# Rooms, and racks on a wall

One rack in the server room, three more beside it, a small one on the wall at reception: show each where it is. On a Mac, press <kbd>Cmd</kbd> where this page says <kbd>Ctrl</kbd>, and <kbd>Option</kbd> for <kbd>Alt</kbd>.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/areas-dark.webp"><img src="images/areas-light.webp" alt="Two rooms side by side: a server room with three racks, and a front desk with a small cabinet on the wall, joined by a dashed cable"></picture>

## Rooms

A room holds any number of racks, side by side. It can be a real room, a corner of one or a whole floor. It is the same thing as a room in [Places](places.md), so labels, lists and **Colour by location** agree with it.

### Make a room

1. Choose the pin beside the tabs. The command is **New room** (<kbd>Shift</kbd>+<kbd>G</kbd>). A design without racks has **Start with a room**.
2. Type a name, such as *Reception*. Pick a colour if you like.
3. Under **Inside**, choose the building or floor it is in, or make one there.
4. Choose the racks to put in it, then **Make room**.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/areanew-dark.webp"><img src="images/areanew-light.webp" alt="The window New room, with a name, colours, the building it is in and the racks to put in it"></picture>

You can also make one while you add a rack, from a rack's details under **Where it is**, or from racks you have chosen, with **Make a room of these**. That is how you split a room in two.

An empty room stays, on the screen and in the file, until you delete it.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/roomempty-dark.webp"><img src="images/roomempty-light.webp" alt="A room without racks beside two others. In the middle it says Add a rack, or drag one here"></picture>

### Add racks to it

1. Choose the plus in the room's head, or **Add a rack** in the middle of an empty one.
2. **Room** says where the rack goes. It starts with the room you are looking at, and can make a new one.
3. **How many** adds up to 50 at once. **Name** is the first one's name, and the others count on: *A-01*, *A-02*, *A-03*.
4. Choose an empty rack or a ready-made one.

If you drop gear from the library on an empty room, NexMap asks which rack to add, and puts the gear in it. To copy a rack into a room, copy it with <kbd>Ctrl</kbd>+<kbd>C</kbd>, click the room, and press <kbd>Ctrl</kbd>+<kbd>V</kbd>.

### Move racks from room to room

- Drag a rack by its name, or by its roof or base. A blue line shows where it will stand, and the room gets a blue frame.
- Or press <kbd>M</kbd> for **Move to room**, type part of the room's name and press <kbd>Enter</kbd>.
- Or choose the room under **Where it is** in the rack's details, or in the menu of the right mouse button.

To move several, choose them first. They move together, by any of these ways.

| To choose | Do this |
| --- | --- |
| One more, or one less | Hold <kbd>Ctrl</kbd> and click its name |
| All from one to another | Click the first name, then hold <kbd>Shift</kbd> and click the last |
| All in a box | Hold <kbd>Shift</kbd> and drag from an empty place |
| All of a room | **Choose its racks** in the room's menu |

Racks without a room stand together at the end, under **No room yet**. If there are no rooms, the row is just a row.

### Rows in a room

Racks in a large room can stand in rows. Choose them, then **Row** in their details or their menu, and **New row**. Each row has its name under it and a gap beside it. A rack you drag between two others joins their row. **Rows** in the room's details renames and deletes them. The racks of a deleted row stay in the room.

### Change a room

Click its name to see its details: what it holds, its racks, its cables to other rooms, and a **Note** for the way there, who has the key and the hours. The three dots in its head have everything it can do. So has the right mouse button, and <kbd>Shift</kbd>+<kbd>F10</kbd>.

| To | Do this |
| --- | --- |
| **Rename the device, cable, room or rack** | Press <kbd>F2</kbd>, or double-click the name of a room or a rack |
| Move it along the row | Drag it by its name, or press <kbd>Alt</kbd>+<kbd>Left</kbd> or <kbd>Alt</kbd>+<kbd>Right</kbd> |
| Make another like it | **Duplicate room**, or <kbd>Ctrl</kbd>+<kbd>D</kbd>: with its rows, racks, gear and the cables inside it |
| Make two rooms one | **Merge into**. Racks, rows and note go to the other room. |
| Say which building or floor it is in | **Inside** |
| **Look at one room, or all** | The target in its head, or <kbd>G</kbd>. <kbd>Esc</kbd> goes back to all. |
| **Close or open a room** | The triangle before its name, or <kbd>T</kbd>. Closed, it shows its name and small outlines. |

Closing a room or looking at it alone changes only what you see, not the design. If the head is too narrow for all its buttons, they are in the menu.

### Delete a room

Choose **Delete room** in its details or its menu, or click its name and press <kbd>Delete</kbd>. An empty room goes at once. If there is something in it, NexMap asks what happens to the racks:

- **Leave them without a room**
- **Move them to another room**, each in the row it was in
- **Delete them too**, with their gear. It says how many racks, devices and cables that is, and how many of the devices are on the diagram as well.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/roomdelete-dark.webp"><img src="images/roomdelete-light.webp" alt="The question before a room with three racks is deleted: leave them without a room, move them to another room, or delete them too, with 28 devices and 62 cables"></picture>

It also names whatever else is in the room, such as devices on the diagram. Those move out and are not deleted. One undo brings all of it back.

### All rooms in one list

**All rooms** (<kbd>R</kbd>), the table beside the tabs, lists every room with its racks, space, power, weight, cables to other rooms and note. Click a line to go there. Each line can add a rack, change the order, and has the same menu as the room itself. With many rooms, type to find one. Below them are your sites, buildings and floors, to rename or delete.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/roomlist-dark.webp"><img src="images/roomlist-light.webp" alt="The window All rooms: ten rooms with racks, space, power, weight, cables and notes, and the buildings they are in"></picture>

**Overview of all racks** (<kbd>O</kbd>) has a card for each room, with its racks drawn small.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/areasoverview-dark.webp"><img src="images/areasoverview-light.webp" alt="An overview with a card for each of ten rooms: its name, its building, small racks and how full it is"></picture>

### Rooms without racks

A room with devices of the network diagram in it and no rack does not show among the racks. Nor does a room that is drawn on a floor plan. You find them in **All rooms**, under **Without racks, on the diagram or a floor plan**. Such a room shows as soon as it has a rack. A room that is nowhere else does show, as it waits for one.

In 3D, rooms stand side by side with their names on the floor. Click the floor for the room's details.

## Cables between rooms

A cable to another room leaves one and enters the other, dashed in between. Each room says where its cables go: *2 to Science, Science block*.

NexMap cannot tell how far one room is from another. So it does not estimate the length of such a cable, and says **not known** until you type it. If you move a rack to another room, estimated lengths that no longer hold are taken out. NexMap says how many, and undo brings them back. Lengths you typed stay. For cables from before NexMap 0.8, a length that matches an estimate NexMap could have made is cleared too.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/areasbetween-dark.webp"><img src="images/areasbetween-light.webp" alt="The list Between rooms: six cables, with the room, rack and port at both ends, and their lengths. One is not known"></picture>

| List | Command | What it holds |
| --- | --- | --- |
| **Rooms** | Show the rooms | Racks, units, power, weight, **To other rooms** and the note |
| **Between rooms** | Show the cables between rooms | Every cable that leaves one room for another, with both ends and its length. One to a phone or a camera too, if you said where that is |

All lists go by the room that is set for a rack. If one stands in another room on a [floor plan](whereabouts.md), a line under the list names it.

They are under **Schedules**. **This room** limits the other lists to the room of the rack.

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
| **Bracket** | Two rails that hold gear [flat against the wall](#vertical-brackets) |

Cabinets and frames for the wall have 4 to 18 units: see [Kinds of rack](rack-gear.md#kinds-of-rack). A floor rack that goes on the wall gets a depth that is usual there, as nothing 900 mm deep hangs on one. Change it under **Depth, mm**.

**Hangs on the wall** adds the weight of the gear to what an empty rack of that size usually weighs. Give the rack a **Weight cap** for its gear, from what its maker says and what the wall takes. The [suggestions](rack-checks.md) then say when there is too much in it. They also mention gear that is deeper than the cabinet, and gear on the rear of a cabinet that does not swing out.

A wall rack hangs at its height in every view, in 3D and on every drawing you export. Until you type the height, NexMap draws it where such a rack usually hangs, and paper says **height not set**.

## Vertical brackets

A vertical bracket holds gear upright and flat against the wall, where a cabinet would stand out too far: behind a counter, in a corridor, in a home lab. It has 1 to 6 units. They count outwards from the wall: U1 is the one next to it.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/bracket-dark.webp"><img src="images/bracket-light.webp" alt="A vertical bracket between a floor rack and a wall cabinet. The fronts of its gear are drawn over a hatched line that stands for the wall, and the gear hangs below them"></picture>

Choose one where you [add a rack](#add-racks-to-it), or turn a rack into one: choose **On a wall**, then **Bracket**. **Kind** has all six sizes. Then say which way the **Ports face**: **Up**, **Down**, **Left** or **Right**, as you stand in front of it.

### Read the drawing

The ports of such gear are on an edge that you cannot see from the front. So NexMap draws a bracket in two parts, one over the other and both to scale:

| Part | What it shows |
| --- | --- |
| The upper one | The fronts, turned towards you, so that you can read and cable them. The hatched line is the wall. The height above it is how far the gear stands out into the room. |
| The lower one | The gear as it hangs, seen from the room, with an arrow for the way its ports face. How far it reaches along the wall is the depth of the gear. A dashed edge is a depth that nobody has typed, so NexMap draws a usual one. |

**Row**, **Single**, the overview, exports and paper all show it like that. **Rear** turns the backs of the gear towards you. In [3D](rack-3d.md) the bracket hangs as in life: tilt the view to look down on ports that face up. Those that face down are easier to cable in the flat view. When the ports face up, the top cover faces the room, so port 1 is on your right as you face the wall.

### Work with it

Put gear in the upper part, and move, swap, cable, label and delete it as in any rack. Click gear in the lower part to choose it.

- **Length, mm** is how far the bracket reaches along the wall. It starts at 500 mm.
- **Above the floor, mm** goes to its lowest edge. Until you type it, the bracket hangs with its top 1.5 metres up when the ports face up, and just under 2 metres otherwise.
- It holds gear by its front only. It has no side rails, so use a power strip that takes a unit, such as **PDU, level (1U, 8 outlets)**.
- Heavy gear is best next to the wall, in U1.

If you turn another rack into a bracket, its gear stays in its units. If something cannot hang there, because it is above U6, on the rear or on the side rails, NexMap names it and changes nothing. Move it first.

**Behind the counter (5U bracket)** is a ready-made one, with its cables. The [suggestions](rack-checks.md#what-is-checked-about-a-vertical-bracket) say what may be wrong with how yours hangs.

## Print it

The [rack drawing](export.md#rack-drawing) and the install packet go room by room. A list of contents comes first, with the racks, space, power, weight and page of each room and the cables between them. Rooms without racks are only listed. Each room then has a page of its own with its racks as they stand, its note and its cables to others, and after it a page for each rack.

**Include** takes one room only, also for lists and [labels](rack-labels.md). **Export room** in its details does the same.

A wall rack on a page of its own hangs nearer the floor than in life, so that you can read it. A break in the line shows that, and the figure beside it is the true height.

## Examples to start from

| Name | What it shows |
| --- | --- |
| Small company, two rooms | A floor rack in the server room and a small one on the wall at reception |
| Server room with three racks | Network, servers and storage side by side, and a wall cabinet at the front desk |
| Office on two floors | One wall cabinet to a floor, joined by two cables up the riser |
| Shop with a back office | The main cabinet on the back office wall, and a small one under the tills |
| Warehouse and its office | An open frame on the office wall, and two cabinets among the shelves |
| School with four rooms | A comms room and three wall cabinets, joined by fibre |
| Two computer rooms | Three racks in each of two rooms, joined by fibre |

They are under **In several rooms** when you start a rack design, and under **Add a rack**. The **Empty room** there has four floor cabinets in one room, and so has the **Data centre row**, with gear and cables.

## Next

- [Cable a rack](rack-cabling.md)
- [What to do next with a rack](rack-checks.md)
- [Places](places.md)
