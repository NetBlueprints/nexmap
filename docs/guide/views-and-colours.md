# Views, colours and styles

The same design can be drawn flat, in 3D or as a blueprint, and coloured by what you want to see. None of this changes the design itself.

## Flat, 3D or blueprint

- **Isometric view** stands your devices on a floor, seen from above a corner. Everything still works: you can move, join and select.
- **Blueprint** draws white on blue paper, with a frame and a title block.

Both are buttons over the drawing. Click again to go back. You can export any of them: see [Diagram](export.md#diagram).

<picture><source media="(prefers-color-scheme: dark)" srcset="images/iso-dark.webp"><img src="images/iso-light.webp" alt="A network drawn in 3D, with the devices standing on a floor"></picture>

<picture><source media="(prefers-color-scheme: dark)" srcset="images/blueprint-dark.webp"><img src="images/blueprint-light.webp" alt="The same kind of network as a blueprint, with a title block in the corner"></picture>

## Colour by what matters

Choose **Colour by** over the drawing.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/colour-dark.webp"><img src="images/colour-light.webp" alt="A network coloured by VLAN, with a legend that counts the devices in each"></picture>

| Choice | Command | Colours by |
| --- | --- | --- |
| **VLAN** | Colour by VLAN | The VLANs on ports, links and subnets |
| **Subnet** | Colour by subnet | The [subnet](addressing.md) a device's address is in |
| **Site** | Colour by site | The site a device stands in |
| **Location** | Colour by location | The exact [place](places.md), such as a room |
| **Status** | Colour by status | Planned, active, maintenance or decommissioned |
| **Vendor** | Colour by vendor | Who makes it |
| **Cable** | Colour by cable | The [kind of cable](rack-cabling.md#kinds-of-cable) each link is, by its ports, its patch cable or its type |
| **Nothing** | Colour by nothing | Turns colours off |

The legend says what each colour means and how many devices have it. Point at a line to pick those devices out. Click lines to keep them picked out, and **Show all** to stop. Lines also differ in pattern, so that you need not tell colours apart. By cable, the legend counts links, and each link says its kind in words.

If the legend is empty, it says what is missing. Colouring by VLAN needs VLANs, for example.

Change a VLAN's colour in the [VLANs panel](vlans.md#name-your-vlans).

## Keep a view

A view keeps the zoom, the position, the style and which layers show. Use it to come back to a part of a large drawing, or as a slide when you [present](present.md).

1. Move and zoom until you see what you want.
2. Choose **Views** at the top, then **Keep this view**.
3. Click its name to change it.

**Show** in the list goes back to a view. The bin deletes it, and leaves the drawing alone.

## Go straight to something

- <kbd>Ctrl</kbd>+<kbd>F</kbd> (<kbd>Cmd</kbd>+<kbd>F</kbd> on a Mac) opens **Find a device or link**. Type part of a name, address, model, role or serial number.
- **Fit to window** (<kbd>Ctrl</kbd>+<kbd>0</kbd>) shows the whole drawing.
- Click in the map at the bottom right to go there.

## What is written on the drawing

These are in [Settings](settings.md#canvas), and count for every project:

- the size of names, and whether addresses show under them
- labels on links, with their speed and VLANs
- the names of ports, once you are close enough to read them
- the dots of the grid.
