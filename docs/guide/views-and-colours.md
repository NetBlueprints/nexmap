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
| **Status** | Colour by status | Planned, active, maintenance or decommissioned. One without a status is **Not set** and has no colour |
| **Vendor** | Colour by vendor | Who makes it |
| **Cable** | Colour by cable | The [kind of cable](rack-cabling.md#kinds-of-cable) each link is, by its ports, its patch cable or its type |
| **Nothing** | Colour by nothing | Turns colours off |

The legend says what each colour means and how many devices have it. Point at a line to pick those devices out. Click lines to keep them picked out, and **Show all** to stop. Lines also differ in pattern, so that you need not tell colours apart. By cable, the legend counts links, and each link says its kind in words.

If the legend is empty, it says what is missing. Colouring by VLAN needs VLANs, for example.

Change a VLAN's colour in the [VLANs panel](vlans.md#name-your-vlans).

## See the sites as cards

Press <kbd>O</kbd>, choose the pin over the drawing, or run **Overview of sites**. Each site is a card with the number of its devices, the worst thing that was [found](checking-your-design.md) there and how many others it has links to. Lines join the cards, and the number on a line says how many links there are. Nothing in the drawing moves.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/sites-dark.webp"><img src="images/sites-light.webp" alt="The overview: a list of ten sites on the left, and a card for each on the right, with lines between them"></picture>

| To | Do this |
| --- | --- |
| Find a site | Type part of its name |
| See what one has links to | Click its card, or go through the list with the up and down arrow keys |
| Open one | Double-click it, or press <kbd>Enter</kbd> |
| See buildings, floors or rooms | Choose it under **By site**, once you have such places |
| Move and zoom | Drag the ground, and use the wheel |
| Go back | <kbd>Esc</kbd>, or **Back to the drawing** |

What has no place is on a card of its own. If nothing has a place yet, the overview takes you to [Places](places.md).

### One site by itself

An open site is shown by itself, just as it is in the drawing. You can change everything in it. What you add is in that site too. The bar over it leads to the sites it has links to, back to the overview, and to the whole design with **Show everything**. <kbd>Esc</kbd> does that too, once nothing is selected. The command is **Show the whole design again**.

Nothing else is gone. It is only out of sight, and it is still checked and exported. If you go to a finding at another site, everything shows again.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/onesite-dark.webp"><img src="images/onesite-light.webp" alt="One branch by itself, with a bar over it that names it and leads to the sites it has links to"></picture>

To give every site room of its own in the drawing, use [Tidy by site](arranging.md#tidy-a-large-network-by-site).

## Hide gear that is only in the rack

Power strips and panels on the diagram can be in the way when you look at the network. Turn off **Show rack-only gear** in the **More** menu, or run **Show or hide rack-only gear**. A note at the bottom right says how many are hidden, and **Show** brings them back.

This only changes what you see. Nothing is deleted, and exports still have all of it. To leave it out of a file, turn off **Draw gear that is only in a rack** in the [export window](export.md#pdf). Which gear that is, you say under [Belongs](devices.md#network-rack-or-both).

## Keep a view

A view keeps the zoom, the position, the style and which layers show. Use it to come back to a part of a large drawing, or as a slide when you [present](present.md).

1. Move and zoom until you see what you want.
2. Choose **Views** at the top, then **Keep this view**.
3. Click its name to change it.

**Show** in the list goes back to a view. The bin deletes it, and leaves the drawing alone.

## Go straight to something

- <kbd>Ctrl</kbd>+<kbd>F</kbd> (<kbd>Cmd</kbd>+<kbd>F</kbd> on a Mac) opens **Find a device or link**. Type part of a name, address, model, role or serial number.
- **Fit to window** (<kbd>Ctrl</kbd>+<kbd>0</kbd>) shows the whole drawing, however large it is.
- Click in the map at the bottom right to go there.
- <kbd>O</kbd> shows [the sites as cards](#see-the-sites-as-cards), with a list to search.

## What is written on the drawing

These are in [Settings](settings.md#canvas), and count for every project:

- the size of names, and whether addresses show under them
- labels on links, with their speed and VLANs
- the names of ports, once you are close enough to read them
- the dots of the grid.
