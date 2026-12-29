# The screen, part by part

A project has two sides, each with a designer of its own: the **diagram**, where you draw the network, and the **racks**. You need not use both. The [project library](library.md) is the screen in front of them. This page shows the diagram's side. [Put a rack together](rack-designer.md#the-rack-designer) shows the other one.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/checks-dark.webp"><img src="images/checks-light.webp" alt="The diagram with every part of the window open: the library, the drawing, the inspector, and the Checks panel below"></picture>

## The bar at the very top

Its middle says which designer you are in. A project that is only a network diagram says **Network diagram**, with **Add racks** beside it. Until you choose that, nothing here is about racks. In a project with both sides, **Diagram** and **Racks** change between them, as do **Go to the diagram** and **Go to the racks**.

A project opens on the side you used last, or on the only side that has something on it.

## The bar at the top

| Part | What it does |
| --- | --- |
| Arrow | Goes back to the project library. Your work is kept. |
| Name | Click it to rename the project. A dot beside it means that there are changes not saved yet. |
| **Undo** and **Redo** | Point at them to see what they would undo or redo. NexMap remembers up to 500 steps. |
| **Views** | [Saved views](views-and-colours.md#keep-a-view) of the drawing. |
| **Find a device** | Finds a device or a link by name, address, model and more. |
| Three dots | Commands that have no button of their own, the settings and help. |
| **Export** and **Save** | See [Export](export.md) and [Saving and recovery](saving.md). |
| Three small squares | Open and close the library, the panels and the inspector. |

The commands behind the squares are called **Show or hide the library**, **Show or hide the panels** and **Show or hide the inspector**. Drag the edge of a part to change its size. In a small window NexMap closes some parts by itself, to leave room for the drawing.

## The library

On the left is every type of device, in groups. Click a group's name to open or close it. Search by type, look, model or everyday word. Below are the [layers](arranging.md#layers).

## The drawing

The bar over the drawing holds the tools. Press the key to change to one.

| Tool | Key | For |
| --- | --- | --- |
| **Select** (the Select tool) | <kbd>V</kbd> | Choosing and moving things |
| **Lasso** (the Lasso tool) | <kbd>Q</kbd> | Choosing by drawing round things |
| **Move the view** (the Pan tool) | <kbd>H</kbd> | Dragging the drawing itself |
| **Connect** (the Connect tool) | <kbd>C</kbd> | [Links](connections.md) |
| **Note** (the Note tool) | <kbd>T</kbd> | [Notes](notes-and-zones.md) |
| **Zone** (the Zone tool) | <kbd>R</kbd> | [Zones](notes-and-zones.md#draw-a-zone) |

After the tools come **Isometric view**, **Blueprint**, **Tidy up**, **Colour by** and **Test**. At the bottom right are the zoom and the map.

### Move around and zoom

- Scroll to move the view. Hold <kbd>Shift</kbd> to go sideways.
- Hold <kbd>Space</kbd> and drag, or drag with the right button.
- Hold <kbd>Ctrl</kbd> (<kbd>Cmd</kbd> on a Mac) and scroll to zoom, or pinch on a touchpad. You can [swap the two](settings.md#mouse-and-touchpad).
- **Fit to window** shows everything, **Actual size** is 100%, and <kbd>2</kbd> does **Zoom to the selection**.
- **Zoom in** and **Zoom out** have buttons and keys too.
- The map appears when part of the drawing is out of sight. Click in it to go there. **Show or hide the map** turns it on and off.

## The inspector

On the right is everything about what you have selected, ready to change. With nothing selected it shows the project: its name and description, some figures, and what to do next. What you type counts at once. There is no button to confirm it.

## The panels

Click a name in the bar below the drawing to open a panel, and again to look at another. The arrow at the right closes it.

| Panel | Command | What it holds |
| --- | --- | --- |
| Inventory | Show the inventory | Every device in a table |
| Links | Show the links | Every link in a table |
| IP plan | Show the IP plan | [Subnets](addressing.md) and the calculator |
| VLANs | Show the VLANs | [VLANs](vlans.md), their colours and who uses them |
| Racks | Show the racks as a table | Space, power and weight of each rack. Shown once there are racks |
| Places | Show the places | [Sites, buildings, floors and rooms](places.md) |
| Checks | Show problems | [What NexMap found](checking-your-design.md) |
| Health | Show health | [How well it copes with failure](health-and-tests.md#the-soundness-score) |
| Rules | Show the rules | [What the design has to keep](rules.md) |
| Path | Check a path | [Whether one device can reach another](health-and-tests.md#check-a-path) |
| Text | Edit as text | [The design as NexText](nextext.md) |
| Compare | Compare versions | [What has changed](versions.md#compare-two-versions) |

[Read a design as tables](tables.md) says how to filter, sort and edit them.

## The line at the bottom

On the left it says how saving stands, such as **Saved** or **Not saved yet**, and what the checks found. Click the second to open Checks. On the right is how much is selected, and how much there is.

## Search for anything

**Search and commands** opens with <kbd>Ctrl</kbd>+<kbd>K</kbd> (<kbd>Cmd</kbd>+<kbd>K</kbd> on a Mac).

<picture><source media="(prefers-color-scheme: dark)" srcset="images/palette-dark.webp"><img src="images/palette-light.webp" alt="Search and commands with &quot;add sw&quot; typed: a list of switches in every look, each to be joined to the selected device"></picture>

Type part of what you want: a command, a device in this design or in another project, a device to add, a ready-made design, or a rule in plain words. Arrow keys move, <kbd>Enter</kbd> chooses and <kbd>Esc</kbd> closes. Type `lifelines` to go to [what runs here](services.md). If that side is off, a line says where to turn it on.

[<picture><source media="(prefers-color-scheme: dark)" srcset="images/film-ten-keys-dark.webp"><img src="images/film-ten-keys-light.webp" alt="Film, no sound: ten keys used one after the other on a small network"></picture>](https://nexmap.xyz/docs/desktop/network-designer/#film-ten-keys)
