# Whereabouts: where everything stands

The diagram shows how things are joined, and the racks show what is in them. **Whereabouts** is the fourth side of a project, and shows where everything is in the building: the floors, their rooms, and each device and rack at its place. On a Mac, press <kbd>Cmd</kbd> where this page says <kbd>Ctrl</kbd>.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/whereabouts-dark.webp"><img src="images/whereabouts-light.webp" alt="The ground floor of an office with its floor plan under it: rooms with names and sizes, desks, a camera and two racks where they stand, and at the left what is not placed yet"></picture>

[<picture><source media="(prefers-color-scheme: dark)" srcset="images/film-where-everything-stands-dark.webp"><img src="images/film-where-everything-stands-light.webp" alt="Film, no sound: a floor plan is dropped in and gets its size, a rack and four devices go to their places, and one of them leads to the rack and back"></picture>](https://nexmap.xyz/docs/desktop/whereabouts/#film-where-everything-stands)

> Want to try it first? **Take the tour** in the menu with three dots shows it on a small sample. **Small office** among the [ready-made designs](examples.md) has a floor of its own to play with.

## Begin

In an open project, choose **Whereabouts** in the bar at the very top. The command is **Go to the floors** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>W</kbd>). Your design has devices already, so NexMap says how many there are to place.

There are two ways to begin:

- **Add a floor plan** takes the drawing of a floor that you have: see [Add a floor plan](#add-a-floor-plan).
- **Start with an empty floor** gives you an empty sheet.

An empty floor gets a size to begin with, which you change at the right under **Width** and **Depth**. Type lengths as you say them: `18 m`, `350 cm` or `60 ft 6 in`. The plus above the list of floors begins the next one, with a plan or with **Add an empty floor**.

If your project has [places](places.md), the lowest floor without a plan is taken. At the right, under **Floor**, you can say that it is another one.

> If you never want to see this side, switch off **Whereabouts: where everything stands** in the [settings](settings.md#canvas). Nothing you have made is lost: a project that has a floor plan keeps it, and shows it.

You have no project yet? Choose **Start from a floor plan** under **New project**, or the command **New project from a floor plan**. The first time you open NexMap, choose **A floor plan** when it asks what you would like to make. **Open a file** with a plan, or a plan dropped on your library, offers **Start a project with it** too. With a photo you can choose **Read devices from it** instead, if it shows a drawing of your network.

## Add a floor plan

1. Choose **Add a floor plan**, or drop the file on the drawing. NexMap takes PDF, PNG, JPG, WebP, GIF and SVG. If you have a DWG or another drawing file, save it as a PDF in the program it was drawn with.
2. If a PDF has several pages, choose the one with the floor. The others are there later: choose **Add another page of the same file**, or the plus above the list.
3. Say how large it is. Click the two ends of something whose length you know, such as a wall, and type how long it is. Something long is more exact than a door.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/whereaboutsscale-dark.webp"><img src="images/whereaboutsscale-light.webp" alt="Setting the scale: a line between the two ends of a wall on a floor plan, and a field for how long it is"></picture>

If the page itself says what scale it has, such as 1:50, NexMap offers that, and says how large the sheet would be. It is only taken when you choose it, as pages are often printed at another size.

You can also choose **Skip for now**. You can draw, place and find everything without a scale, but nothing has a length. **Set the scale of the floor** is there whenever you know it, also to correct one. Nothing on the floor moves.

If you drop a file while a floor is open, NexMap asks whether it is a floor of its own or the picture under this one. Reading a large plan takes a few seconds, and you can cancel it.

A plan you add is kept in your project. The file it came from is not changed, and not needed any more.

### Get it to lie right

These are at the right under **Picture**, when nothing on the floor is chosen. Each is one step to undo.

| You want to | Choose |
| --- | --- |
| See the picture less or more | **Strength** |
| Turn it by a quarter | **Turn** |
| Make a crooked scan straight | **Straighten**, then click the two ends of a wall that should be level or upright |
| Leave out the title, or a second floor on the same page | **Crop**, then drag round what is this floor |
| Have the rest of the page back | **Show the whole page** |
| Keep only what is shown, for good | **Throw the rest away** |
| Make a floor of another part of the page | **Another floor on this page** |

The commands for these are **Turn the floor**, **Straighten the floor** and **Show only a part of the page**. **Turn** and **Straighten** turn the rooms and things as well, so that all of it still fits. In dark mode, a white plan is shown dark, with its colours kept.

> **Crop** leaves the rest out of sight. The whole page is still in the project, and goes along when you pass the project file on. **Throw the rest away** takes it out: NexMap asks first, and it is one step to undo. A [safe copy](passwords.md#save-a-safe-copy) never has more than the part that is shown.

### With the keyboard

Wherever you click points, for a scale, a room, a crop or a distance, the arrow keys move a cross instead, and with <kbd>Shift</kbd> further. <kbd>Enter</kbd> sets a point there. For a room, <kbd>Enter</kbd> once more on the last corner ends it. <kbd>+</kbd> comes closer for a more exact one.

### When the plan is drawn anew

Choose **Replace** and the new file. The rooms, devices and racks stay where they are, and the new picture lies where the old one was. If it has another shape, NexMap asks you to line it up: click a corner in the picture and then where that corner belongs, and the same with a second corner far from the first. **Line up with the rooms**, or the command **Line up the picture with the rooms**, does this at any time.

If the picture is missing or cannot be read, the floor goes on without it, with all that is on it.

## Draw the rooms

1. Choose **Room** at the top, or run **Draw a room** (<kbd>R</kbd>).
2. Drag from one corner to the other. For other shapes, click corner by corner. With a floor plan below, draw over its walls. The length of each wall is beside it, and corners keep to those of other rooms and to right angles.
3. Click the first corner again, or press <kbd>Enter</kbd>. <kbd>Backspace</kbd> takes the last corner back, and <kbd>Esc</kbd> leaves it.
4. Say which room it is. All rooms of your project are in the list, and the one that fits best is on top. Type a name that is not there, and it is a new room.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/whereaboutsroom-dark.webp"><img src="images/whereaboutsroom-light.webp" alt="Drawing a room: three walls with their lengths beside them, and the fourth on its way to the pointer"></picture>

To change a room, choose it. Drag a corner or a wall, click a wall twice for one more corner, and press <kbd>Backspace</kbd> with the pointer on a corner to take that away. **Say which room it is** (<kbd>F2</kbd>) opens the list again. **Delete the drawn walls** leaves the room and all that is in it in your project.

A room may be drawn in two parts, also on two floors. They belong together.

## Place devices and racks

At the left, under **Not placed yet**, is everything that is on no floor. What belongs to this floor comes first. The field above the list finds the rest: see [Find something](#find-something).

- Drag one onto the plan.
- Or click it, and click where it stands. The next one is in your hand at once, until you press <kbd>Esc</kbd>.
- Or with the keyboard: <kbd>Enter</kbd> on one in the list, the arrow keys to move it, and <kbd>Enter</kbd> to put it down.
- Or choose a room and **Put all of this room here** (<kbd>P</kbd>). Everything that is said to be in it is put there in rows, and you drag it to where it really is.

If you put something in a room that is not written down as its room, NexMap offers to set that. It never does so by itself.

The Internet line, cloud services and virtual machines are at the end of the list, under **Not on a floor**. They are not counted as missing, and can be placed all the same.

What is mounted in a rack is not in the list, as it stands where its rack does.

## Find something

**Search all floors** (<kbd>Ctrl</kbd>+<kbd>F</kbd>) looks for devices, racks, rooms, floors and people on every floor. Besides a name, type an address, a serial number, an asset tag, an owner, or several words such as `camera reception`.

What stands on a floor comes first, each with its floor and room. What is not placed yet comes after it. The arrow keys choose one, and <kbd>Enter</kbd> goes there, also to another floor. The field keeps the keyboard, so <kbd>Down</kbd> and <kbd>Enter</kbd> go on to the next. <kbd>Enter</kbd> on something that is not placed puts it in your hand.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/whereaboutssearch-dark.webp"><img src="images/whereaboutssearch-light.webp" alt="The search over all floors: desks that stand on a floor, each with its floor and room, and Enter goes to the first"></picture>

- A device in a rack is where its rack is, and NexMap says at which unit.
- Somebody is found at the devices they use, or in their room.

### From the other sides, and back

**Show in Whereabouts** leads from the other sides to where a thing stands: in the menu of a right click and in the details of a device, a rack or a room, and in Lifelines also of a service or of people. In the rooms of Lifelines it is a button at the top. The command **Show where it stands** does it for what is chosen.

From here, **On the diagram** and **Open in Racks** go the other way, and **In Lifelines** shows what runs on a machine or what a room looks like there.

After following such a link, **Back to** beside the name of the project returns you to where you were. The command is **Go back to where you came from** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>B</kbd>), and the back button of a mouse does it too.

### What it is joined to

Choose a device, and **Joined to** at the right says where its cables go, such as `Switch 1 port 7`. Cables are followed through patch panels. Click one to go to the device at the other end.

- **Cable** is a cable drawn in the racks. **Ends here** is one that leads to this port, where nobody said how it goes on.
- **On the diagram** is a link of the diagram without a cable yet. Where nobody said the port either, it says **Drawn on the diagram, no port yet**.
- **Wi-Fi** is a wireless link, and **Power** is a power cord.
- **No cable known yet** means that nobody has drawn one. NexMap does not guess.

## Move, turn and take away

**Choose and move things** (<kbd>V</kbd>) is the tool for all of this. Drag what you want to move, or use the arrow keys: a short step each, and a longer one with <kbd>Shift</kbd>. Hold <kbd>Shift</kbd> and click to choose several, or hold it and drag a frame round them.

**Turn to the right** (<kbd>T</kbd>) and **Turn to the left** (<kbd>Shift</kbd>+<kbd>T</kbd>) say which way the front looks. It is shown for what has a direction, such as a camera, a screen or a rack. What hangs on a ceiling, such as an access point, has **No direction** until you turn it.

The blue shape in front of a camera is only its direction. It does not show how far or how wide the camera sees.

With several chosen, the details at the right say how many there are and offer:

- **Align** at the left, the centre, the right, the top, the middle or the bottom, and **Space evenly** across or down, which needs three or more. Racks go by their sides, everything else by its middle. The menu of a right click has the same.
- **Turn left** and **Turn right**, for all of them.
- **Change all**: the kind, the status, the room, the owner and more, for all the devices among them. What you leave alone stays as it is. If only one device is among racks, these are its own details.
- **Take them off the plan**.

Each of these is one step, so one undo takes it back.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/whereaboutsseveral-dark.webp"><img src="images/whereaboutsseveral-light.webp" alt="Three things chosen on a floor, with buttons to align, space and turn them, and the fields that are changed for all of them"></picture>

**Take off the plan** (<kbd>Delete</kbd>) puts a thing back under **Not placed yet**. It stays in your project.

The details at the right are the same as beside the diagram, with where it stands above them. **On the diagram** or **Open in Racks** goes to where it is drawn, as **Show where it is drawn** does in the menu of a right click, and **Take off** takes it off the plan.

## Print it, hand it over, show it

**Export** begins with the floor that is open, as a PDF, PNG or SVG with a scale bar and a legend. See [Floor plan](export.md#floor-plan). The [handoff package](export.md#handoff-package) has all floors in one PDF. A sheet, a documentation and an interactive page do not have the floors, and say so.

Of a page under a floor, only the part that is shown ever goes into such a file.

To show the floors on the whole screen, [present](present.md) them with <kbd>F5</kbd>.

## Look around

Pan and zoom as on the diagram. **Fit to window** (<kbd>F</kbd>) shows all of the floor. **The next floor** and **The floor before** are <kbd>Page Down</kbd> and <kbd>Page Up</kbd>. Drag the floors in the list to put them in order.

Racks are as large as they really are. Devices keep a size you can read, become dots where they are close together, and are counted when you are far out. Come closer to see them one by one.

**Measure between two points** (<kbd>M</kbd>) says how far two points are apart.

**Show or hide the floors** and **Show or hide the details** make room for the drawing. In a small window there is one of them at a time.
