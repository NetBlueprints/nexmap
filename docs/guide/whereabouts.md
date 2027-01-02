# Whereabouts: where everything stands

The diagram shows how things are joined, and the racks show what is in them. **Whereabouts** is the fourth side of a project, and shows where everything is in the building: the floors, their rooms, and each device and rack at its place. On a Mac, press <kbd>Cmd</kbd> where this page says <kbd>Ctrl</kbd>.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/whereabouts-dark.webp"><img src="images/whereabouts-light.webp" alt="The ground floor of an office with its floor plan under it: rooms with names and sizes, desks, a camera and two racks where they stand, and at the left what is not placed yet"></picture>

[<picture><source media="(prefers-color-scheme: dark)" srcset="images/film-where-everything-stands-dark.webp"><img src="images/film-where-everything-stands-light.webp" alt="Film, no sound: a floor plan is dropped in and gets its size, a rack and four devices go to their places, and one of them leads to the rack and back"></picture>](https://nexmap.xyz/docs/desktop/whereabouts/#film-where-everything-stands)

> Want to try it first? **Take the tour** in the menu with three dots shows it on a small sample. **Small office** among the [ready-made designs](examples.md) has a floor of its own to play with.

## Begin

In an open project, choose **Whereabouts** in the bar at the very top. The command is **Go to the floors** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>W</kbd>). NexMap says how many devices there are to place.

There are two ways to begin:

- **Add a floor plan** takes the drawing of a floor that you have: see [Add a floor plan](floor-plans.md).
- **Start with an empty floor** gives you an empty sheet.

An empty floor gets a size to begin with, which you change at the right under **Width** and **Depth**. Type lengths as you say them: `18 m`, `350 cm` or `60 ft 6 in`. The plus above the list of floors begins the next one, with a plan or with **Add an empty floor**.

If your project has [places](places.md), the lowest floor without a plan is taken. At the right, choose **Say which floor it is** or **This plan shows another floor**.

> If you never want to see this side, switch off **Whereabouts: where everything stands** in the [settings](settings.md#canvas). Nothing you have made is lost: a project that has a floor plan keeps it, and shows it.

You have no project yet? Choose **Start from a floor plan** under **New project**, or the command **New project from a floor plan**. The first time you open NexMap, choose **A floor plan** when it asks what you would like to make. **Open a file** with a plan, or a plan dropped on your library, offers **Start a project with it** too. With a photo you can choose **Read devices from it** instead, if it shows a drawing of your network.

A plan can be a PDF or a picture. How to give it its size, straighten it, keep a part of it, or replace it is under [Floor plans](floor-plans.md).

## Draw the rooms

1. Choose **Room** at the top, or run **Draw a room** (<kbd>R</kbd>).
2. Drag from one corner to the other. For other shapes, click corner by corner. With a floor plan below, draw over its walls. The length of each wall is beside it, and corners keep to those of other rooms and to right angles.
3. Click the first corner again, or press <kbd>Enter</kbd>. <kbd>Backspace</kbd> takes the last corner back, and <kbd>Esc</kbd> leaves it.
4. Say which room it is. All rooms of your project are in the list, also those that only a list you imported names, and the one that fits best is on top. Type a name that is not there, and it is a new room.

What stands within the walls already is written into the room in the same step. If something of it is said to be in another room, NexMap asks once, for all of that.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/whereaboutsroom-dark.webp"><img src="images/whereaboutsroom-light.webp" alt="A selected room on the floor plan, with wall lengths and room controls on the right"></picture>

To change a room, choose it. Drag a corner or a wall, click a wall twice for one more corner, and press <kbd>Backspace</kbd> with the pointer on a corner to take that away. **Say which room it is**, **It is another room**, <kbd>F2</kbd> or a double-click on the name opens the list. **Delete the drawn walls** leaves the room and all that is in it in your project.

A room may be drawn in two parts, also on two floors. They belong together.

> If your devices came from a list with a column for the room, such as "Open office", these names are your rooms. Draw the room and choose the name, and all that the list has there belongs to it. **Put into it** then places the rest of them. Capitals and spaces make no difference. If the list says "Finch Lane, Ground floor, Reception" and the floor is in those places already, the new room is only called "Reception".

## Add a device

**Add a device to the floor** (<kbd>A</kbd>) is the button **Add a device** at the left. Choose what it is: access points, cameras, printers and what else mostly stands on a floor are on top, and typing finds every other kind. Then click where it stands. The next one of the same kind is in your hand at once, until you press <kbd>Esc</kbd>. With the keyboard, the arrow keys move it and <kbd>Enter</kbd> puts it down.

Or double-click on the plan where it stands, or choose **Add a device here** in the menu of a right click. That adds one, and **Another** beside the message goes on with the same kind.

For a **Rack**, NexMap asks how high it is, with the usual one on top, in units (1U is about 4.4 cm) and in metres or feet. It is a real rack, in [Racks](rack-designer.md) as well, in the room where you put it, or else on that floor.

Select a rack and choose **Put something in it** at the right. Pick gear to put it in the rack. Gear waiting for a rack comes first. Heavy gear goes low, the rest high, where there is room. Move it in Racks. For new gear, **Another** in the message adds one more of the same kind.

It gets a name, which you change with a double-click, and belongs to the room it stands in. It is on the diagram too.

**Have a list? Import it** takes many at once: see [Bring in what you have](import.md).

## Place devices and racks

At the left, under **Not placed yet**, is everything that is on no floor. What belongs to this floor comes first. The field above the list finds the rest: see [Find something](#find-something).

- Drag one onto the plan.
- Or click it, and click where it stands. The next one is in your hand at once, until you press <kbd>Esc</kbd>.
- Or press <kbd>Enter</kbd> on one in the list, move it with the arrow keys, and press <kbd>Enter</kbd> again.
- Or choose a room and **Put all of this room here** (<kbd>P</kbd>). Everything that is said to be in it is put there in rows, and you drag it to where it really is.

If you put something in a room that is not written down as its room, NexMap offers to set that. It never moves something to another room by itself. Until you set it, the inventory and the documentation say both, such as "Open office, written down for Copy room".

The Internet line, cloud services and virtual machines are at the end, under **Not on a floor**, and are not counted as missing.

What is mounted in a rack is not in the list, as it stands where its rack does.

## Find something

**Search all floors** (<kbd>Ctrl</kbd>+<kbd>F</kbd>) looks for devices, racks, rooms, floors and people on every floor. Besides a name, type an address, a serial number, an asset tag, an owner, or several words such as `camera reception`.

What stands on a floor comes first, each with its floor and room. A room that is only written down says **not drawn**. What is not placed yet comes after it. The arrow keys choose one, and <kbd>Enter</kbd> goes there, also to another floor. The field keeps the keyboard, so <kbd>Down</kbd> and <kbd>Enter</kbd> go on to the next. <kbd>Enter</kbd> on something that is not placed puts it in your hand.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/whereaboutssearch-dark.webp"><img src="images/whereaboutssearch-light.webp" alt="The search over all floors: desks that stand on a floor, each with its floor and room, and Enter goes to the first"></picture>

- A device in a rack is where its rack is, and NexMap says at which unit.
- Somebody is found at the devices they use, or in their room.

### From the other sides, and back

**Show in Whereabouts** leads from the other sides to where a thing stands: in the menu of a right click and in the details of a device, a rack or a room, and in Lifelines also of a service or of people. In the rooms of Lifelines it is a button at the top. The command **Show where it stands** does it for what is chosen.

From here, **On the diagram** and **Open in Racks** go the other way, and **In Lifelines** shows what runs on a machine or what a room looks like there.

After following such a link, **Back to** beside the name of the project returns you to where you were, with what was chosen there in sight. The command is **Go back to where you came from** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>B</kbd>), and the back button of a mouse does it too.

### What it is joined to

Choose a device, and **Joined to** at the right says where its cables go, such as `Switch 1 port 7`. Cables are followed through patch panels. Click one to go to the device at the other end, and **Back to** there returns to the first.

- **Cable** is a cable drawn in the racks. **Ends here** is one that leads to this port, where nobody said how it goes on.
- **On the diagram** is a link of the diagram without a cable yet. Where nobody said the port either, it says **Drawn on the diagram, no port yet**.
- **Partly drawn** is a line to a port of a patch panel, and a cable from there. It names the device at the far end, and the panel on the way. No cable is recorded for the way to the panel yet.
- **Wi-Fi** is a wireless link, and **Power** is a power cord.
- **No cable known yet** means that nobody has drawn one. NexMap does not guess. **Connect it to a port** begins a cable there and shows the racks. Click the port for it, and **Back to** returns. If no rack has a free port that fits, it says so.

## Move, turn and take away

**Choose and move things** (<kbd>V</kbd>) is the tool for all of this. Drag what you want to move, or use the arrow keys: a short step each, and a longer one with <kbd>Shift</kbd>. Hold <kbd>Shift</kbd> and click to choose several, or hold it and drag a frame round them. **Choose everything in the room or on the floor** (<kbd>Ctrl</kbd>+<kbd>A</kbd>) takes all in the chosen room, or without one all on the floor.

**Turn to the right** (<kbd>T</kbd>) and **Turn to the left** (<kbd>Shift</kbd>+<kbd>T</kbd>) say which way the front looks. It is shown for what has a direction, such as a camera, a screen or a rack. What hangs on a ceiling, such as an access point, has **No direction** until you turn it.

The blue shape in front of a camera is only its direction. It does not show how far or how wide the camera sees.

With several chosen, the details at the right say how many there are and offer:

- **Align** at the left, the centre, the right, the top, the middle or the bottom, and **Space evenly** across or down, which needs three or more. Racks go by their sides, everything else by its middle. The menu of a right click has the same.
- **Turn left** and **Turn right**, for all of them.
- **Change all**: the kind, the status, the room, the owner and more, for all the devices among them. What you leave alone stays as it is. If a rack or a cabinet is chosen too, the status and the owner also go for what is in it, and a line below says for how many. If only one device is among racks, these are its own details.
- **Take them off the plan**.

Each of these is one step, so one undo takes it back.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/whereaboutsseveral-dark.webp"><img src="images/whereaboutsseveral-light.webp" alt="Three things chosen on a floor, with buttons to align, space and turn them, and the fields that are changed for all of them"></picture>

**Take off the plan** (<kbd>Delete</kbd>) puts a thing back under **Not placed yet**. It stays in your project.

The details at the right are the same as beside the diagram, with where it stands above them. **On the diagram** or **Open in Racks** goes to where it is drawn, as **Show where it is drawn** does in the menu of a right click, and **Take off** takes it off the plan.

## Print it, hand it over, show it

**Export** begins with the floor that is open, as a PDF, PNG or SVG with a scale bar and a legend. See [Floor plan](export.md#floor-plan). The [handoff package](export.md#handoff-package) has all floors in one PDF. A sheet, a documentation and an interactive page do not have the floors, and say so.

Of a page under a floor, only the part that is shown ever goes into such a file.

To show the floors on the whole screen, [present](present.md) them with the button beside **Export**, or with <kbd>F5</kbd>.

## Look around

Pan and zoom as on the diagram. **Fit to window** (<kbd>F</kbd>) shows all of the floor. **The next floor** and **The floor before** are <kbd>Page Down</kbd> and <kbd>Page Up</kbd>.

Double-click a floor in the list to give it another name, or use **Rename the floor**. **Rename it, or say which room it is** (<kbd>F2</kbd>) is for the device, the rack or the room that is chosen, as a double-click on it is. Drag the floors to put them in order, or use **Move the floor up in the list** (<kbd>Alt</kbd>+<kbd>Up</kbd>) and **Move the floor down in the list** (<kbd>Alt</kbd>+<kbd>Down</kbd>). The menu of a right click has all of this, and **Delete the plan of the floor**. That says how many places go with the plan. The devices and racks stay in your project.

Racks are as large as they really are. Devices keep a size you can read, become dots where they are close together, and are counted when you are far out. Come closer to see them one by one.

**Measure between two points** (<kbd>M</kbd>) says how far two points are apart.

**Show or hide the floors** and **Show or hide the details** make room for the drawing. In a small window there is one of them at a time.

### With the keyboard

Wherever you click points, for a scale, a room, a crop or a distance, the arrow keys move a cross instead, and with <kbd>Shift</kbd> further. <kbd>Enter</kbd> sets a point there. For a room, <kbd>Enter</kbd> once more on the last corner ends it. <kbd>+</kbd> comes closer, and the steps get smaller.

To choose several, go to the first with <kbd>Tab</kbd> and press <kbd>Enter</kbd> to keep it. <kbd>Tab</kbd> then goes on with a ring, and <kbd>Enter</kbd> adds what is in it, or lets go of it.
