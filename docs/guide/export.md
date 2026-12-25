# Export

Take a design with you as a picture, document, list, or whole package. On a Mac, press <kbd>Cmd</kbd> where this page says <kbd>Ctrl</kbd>.

1. Choose **Export**, or press <kbd>Ctrl</kbd>+<kbd>E</kbd>.
2. Choose what you want on the left. The middle shows what the file will hold.
3. Set the choices on the right.
4. Choose **Save as...** For large things the button says **Make and save...** You can go on working while NexMap makes them.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/export-dark.webp"><img src="images/export-light.webp" alt="The export window: the kinds of export on the left, a preview of a diagram, and its choices on the right"></picture>

**Include** cuts it down to what you had selected, or to one rack. Nothing is exported anywhere but to the file you choose.

## Picture

### Diagram

A picture for a document, chat or slide.

| Choice | Values |
| --- | --- |
| **File type** | PNG, JPG or SVG. An SVG stays sharp at any size. |
| **Style** | Flat, 3D or Blueprint |
| **Background** | White, Dark or None. JPG has no see-through ground. |
| **Colour by** | The same as [on the screen](views-and-colours.md#colour-by-what-matters) |
| **Names and labels** | On or off |
| **Weak points** | Marks single points of failure |
| **Size** | 1 to 4 times, for PNG and JPG |

Hidden layers are left out. A picture is at most 16,384 pixels on a side. If you ask for more, NexMap makes it smaller and says so.

### Rack drawing

Every rack from the front and the back, as PDF, PNG or SVG. **The back**, **Patch cables** and **Names** can be left out. A key names the [kinds of cable](rack-cabling.md#kinds-of-cable) that are drawn. Notes, title blocks and legends come along. Cables between racks are left out of the drawing. They are in the cable list. Racks on a wall hang at their height, and racks in rooms come [room by room](rack-areas.md#print-it). **Include** takes one room or one rack only.

## Document

### PDF

For printing or sending. Choose the **Paper** (A4, A3 or Letter), **Landscape** or **Portrait**, and the **Pages**:

- **Whatever reads best**: one page while the names can be read, and more if not.
- **One page**.
- **Sheets with an index**: overlapping sheets, and a page that shows which is where.
- **A page for each zone or site**. Links that leave a page say which page they go to.

If your design has [rules](rules.md), they follow with whether each is kept.

### Interactive page

One web page that anyone can open, pan, zoom and search, without NexMap and without a connection. Click a device to see its address, model and links. Serial numbers, notes and prices are not in it.

### Documentation

The design as built: inventory, addresses, ports, racks, rules and findings. As a web page, which also prints well, or as Markdown for a wiki.

### Install packet

For the person at the rack: the drawing of each rack, room by room if you use [rooms](rack-areas.md#print-it), then every cable, power cord and part, with a box to tick. As PDF or PNG. Several pages of PNG come in a ZIP.

## Data

### Lists for a spreadsheet

These are CSV files. They open in any spreadsheet.

| List | Rows |
| --- | --- |
| **Devices** | Every device with all its details |
| **Links** | Every connection |
| **Ports** | Every port with its device, connector, module, speed, VLAN, address, side and part. It can be [imported](import-spreadsheets.md#ports) again. |
| **Rules** | Every rule, whether it holds, and what breaks it |
| **Cables** | Every patch cable with both ends, their racks and rooms, colour, label, length, kind, modules and feed. The heading says `length_m` or `length_ft`, by your [settings](settings.md#canvas). |
| **Power cords** | Which device plugs into which outlet |
| **Power strips** | The load on every strip and UPS |
| **Parts list** | What to order: one row for each make and model, each kind of module, and each kind and length of cable |

A cell that a spreadsheet would run as a formula gets a quote mark in front, so that opening a list is safe.

## For the gear

- **Device configs**: see [Starter configurations](device-configs.md).
- **Labels**: see [Labels](rack-labels.md).

## Whole project

### Handoff package

Everything in one ZIP. A design that is only racks comes without the diagram and the links. Otherwise it is the project file, the diagram as SVG, PNG and PDF, the documentation, the lists, and a report of the checks. For racks it adds the drawing, the install packet, the rack lists and a list of the [rooms](rack-areas.md). **Starter configs** can be left out.

> [!WARNING]
> Anyone with the package can open everything in it. If your project has a password, only the project file in it stays protected.

### Safe copy

The same design without its identity: see [Save a safe copy](passwords.md#save-a-safe-copy).

## While a large file is made

Choose **Leave it to run** and carry on. A card at the edge of the window shows how far it is, and says when it is done. **Show in folder** takes you to the file. **Stop** throws it away.

If a file could not be saved, the message says why. NexMap never replaces a file that it did not ask you about.

## Your name on it

Your name stands on blueprints, PDFs, documentation and install packets. Change it or take it out under [You and your library](settings.md#you-and-your-library).
