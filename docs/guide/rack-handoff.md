# Notes, lists and drawings of racks

For whoever does the work: notes beside the rack, lists of cables and power, and drawings to print.

## Notes on the drawing

Show one rack with **Single**. Notes stand beside it, on the screen and in every rack drawing you export.

- **Add a note to the rack** (<kbd>Shift</kbd>+<kbd>N</kbd>) adds one. If a device is chosen, the note points at it. Write it in the details, with [the same formatting](notes-and-zones.md#format-the-text) as on the diagram.
- **Add a title block to the rack** writes the project, the rack, where it stands, the date, its height and how many devices it holds.
- **Add a legend to the rack** says how many cables there are of each colour.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/racknotes-dark.webp"><img src="images/racknotes-light.webp" alt="A rack with three notes beside it: one about a swap on Friday, a title block and a legend of cable colours"></picture>

Drag a note to move it, or its right edge to change its width. <kbd>Alt</kbd> and the arrow keys (<kbd>Option</kbd> on a Mac) move it too. **Points at** in its details says which device it is about.

A title block and a legend are written from the design. When the design changes, NexMap says so in the note's details, and **Bring up to date** writes them again.

## Lists

Choose **Schedules** at the bottom right, or one of these commands:

| List | Command | What it holds |
| --- | --- | --- |
| **Cables** | Show the cable schedule | Every cable: label, kind, both ends, units, length, the modules at its ends and the managers it runs through |
| **Power cords** | Show the power cords | Which outlet each device plugs into. **Drawn** is a cord you drew, and **planned** one that counts as plugged in there. Cords into a transfer switch, a UPS or a strip are listed when they are known. An input of a transfer switch that has no cord yet, while the other one has, is **not plugged in**, with the outlet that is free for it. The cord of a power strip itself is there only if you drew it, and the list says how many strips have none |
| **Power strips** | Show the power strips | The rating and load of each strip and UPS, now and if the other feed fails. A UPS without a feed or a rating is listed too, and says what is missing |
| **Materials** | Show the materials | [What to order](#what-to-order) |
| **Rooms**, **Between rooms** | Show the rooms, Show the cables between rooms | [What each room holds, and the cables from one to another](rack-areas.md#cables-between-rooms) |
| **Diagram** | Show what is drawn against what is patched | [Where the two differ](rack-checks.md#compare-the-diagram-with-the-cabling) |

<picture><source media="(prefers-color-scheme: dark)" srcset="images/schedule-dark.webp"><img src="images/schedule-light.webp" alt="The cable schedule under three racks, with the label, ends, units, length and route of each cable"></picture>

**This rack**, **This room** and **All racks** decide how much is listed. In a project with a diagram, **Cords** and **Strips** stand for the two power lists. If there are cables of several kinds, **Every kind** picks one. Click a line to go to what it is about. The arrow at the right exports the list you see.

A project from elsewhere may have prices for its gear. **Materials** adds them up, and says how many items have one. The app has no field to type a price, and without one the list has no column for it.

### What to order

**Materials**, and **Parts list** in the export window, have one line for each make and model, each kind of [module](rack-cabling.md#something-in-between), and each kind and length of cable.

- Gear without a model has its name from the library, such as **Cable manager (1U)** or **48-port PoE switch, 4 uplinks**. Where you changed its ports, the list says what is known: **Switch, 12 ports, 1U**.
- **Planned, not drawn yet** marks power cords that your gear needs and nobody has drawn. Once you draw one, it is in the line of the cords that are there, and never in both. They are counted in racks with a power strip or a UPS that feeds a rack. **Plug and length not known** stands where no outlet is free or a feed has no strip.
- A power strip has a cord of its own, into a UPS or the wall. NexMap cannot know which, so it is counted only once you draw it. The list says how many strips have none, also in the file.
- **AOC, too long for a DAC** is a cable that became an optical one because of its length. NexMap says so when that happens. A kind that you set for a cable or import stays.
- The internet provider, and what runs in a cloud or on a machine, is no part and is not listed.
- Racks, screws, cage nuts, jacks and boxes of cable are not in the list, so add what you need of them yourself.
- A link on the diagram without a cable has no kind and no length. The list does not count it, and says how many there are.

A list of one rack or room says how many things of your project stand outside it, such as access points and outlets. **Include everything** in the export window takes them all, and a project without racks has a parts list too.

## Drawings to print

**Export** in the rack designer starts with the rack you are looking at, and holds only racks. **Take the whole design** goes to the [sheet](sheet.md), which has the network and the services as well.

- **Rack drawing** has every rack from the front and the back, as PDF, PNG or SVG. Each [kind of cable](rack-cabling.md#kinds-of-cable) has its own form, and a key below the racks names those that are there, so a print in black and white says the same. Cables to other racks are not drawn. Each rack has a line below it that counts them and names those racks, and the cable list has them all.
- **Install packet** has that, and then every cable, power cord and part. Each cable and cord has one box to tick. Above the power strips it says how many of the devices behind the loads are only planned or out of use. The heading tells cables between gear in racks from those to things outside them. Racks in [rooms](rack-areas.md#print-it) come room by room, after a list of contents.
- [Labels](rack-labels.md) go on the cables, devices and panels.

[Export](export.md) explains the choices each has.

## Before you go to the site

1. Look through the [suggestions](rack-checks.md) and put right what is under **Fix first**.
2. Choose **Estimate cable lengths**, so that you bring the right cables.
3. Print the **Install packet**, and labels for the cables.
4. Save a [version](versions.md) with a name, such as *As planned for Friday*. Afterwards you can compare it with what was really done.
