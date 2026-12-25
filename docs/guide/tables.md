# Read a design as tables

Sometimes a list says more than a drawing. The panels under the drawing show the design as tables, and you can edit some of them right there. On a Mac, press <kbd>Cmd</kbd> where this page says <kbd>Ctrl</kbd>.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/inventory-dark.webp"><img src="images/inventory-light.webp" alt="The inventory: a table of every device with its type, address, role, model and status"></picture>

## Which table shows what

| Panel | Columns | Edit it here |
| --- | --- | --- |
| **Inventory** | Name, type, address, role, vendor, model, location, status | No |
| **Links** | Both ends with their ports, type, speed, VLANs | No |
| **IP plan** | Range, name, gateway, VLAN, how much is in use, notes | Yes |
| **VLANs** | Number, name, used by, notes | Yes |
| **Racks** | Rack, place, units used, devices, power, weight, notes | No |

Open them from the bar below the drawing. The numbers beside their names say how many rows there are.

## Work with a table

- Click a heading to sort by it, and again to turn the order round. Names sort the way people count, so SW-2 comes before SW-10.
- Type in the filter to show only rows that hold those words.
- Click a row to select the device or link and bring it into view. Arrow keys and <kbd>Enter</kbd> do the same.
- In a table you can edit, click a cell and type.

A rack's row opens the rack in the rack designer. A rack that holds, draws or weighs more than it can take is marked, in words as well as in colour.

> [!TIP]
> To change many devices, sort or filter to see which ones you mean, then select them on the drawing and use the [inspector](devices.md#change-several-devices-at-once). For really many, [edit the design as text](nextext.md) or [import a spreadsheet](import-spreadsheets.md).

## Take a table with you

**Export** has the same lists as files for a spreadsheet: **Devices**, **Links**, **Rules** and four lists about racks. See [Lists for a spreadsheet](export.md#lists-for-a-spreadsheet).

## Read the whole design as text

**Topology outline** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>O</kbd>) lists every device in reading order, with what it is joined to, then the subnets, VLANs and racks. It suits screen readers. It also gives anyone a quick view of a design they do not know.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/outline-dark.webp"><img src="images/outline-light.webp" alt="The topology outline: each device with its type and address, and under it the devices it is joined to"></picture>

In the outline you can:

- search it by typing
- click a device to go to it on the drawing
- copy all of it as plain text.

[Accessibility](accessibility.md) has more for people who do not use a mouse or a screen.
