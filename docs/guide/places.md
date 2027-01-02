# Places: sites, buildings, floors and rooms

Say where things stand, and ports, labels and schedules show the full path, such as `HQ/28/RK001/SW01/Gi1/0/13`.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/places-dark.webp"><img src="images/places-light.webp" alt="The Places panel: a tree of a site, a building, floors and rooms, with the details of a comms room beside it"></picture>

## Make a tree of places

1. Open **Places** below the drawing. The command is **Show the places**.
2. Choose **Add a site**. Type its name, and a **Short code** such as `HQ`. Paths use the code when there is one.
3. With the site chosen, choose **Add a building inside**. Go on with floors, rooms and rows.

You can leave levels out. A site with only rooms is fine. If the order is unusual, such as a floor inside a room, the checks mention it.

| To | Do this |
| --- | --- |
| Move a place | Drag it onto another, or onto the empty part of the list to put it at the top |
| Move it with the keyboard | Choose it, then <kbd>Alt</kbd> and the arrow keys (<kbd>Option</kbd> on a Mac) |
| Change its kind | **Kind** |
| Put it inside another | **Inside** |
| Give it a colour | **Colour**. **Colour by location** then comes as near to it as it can. |
| Delete it | The bin. What was in it is kept, and moves out. |

## Put things in a place

- For **devices**, choose the place and select the devices on the drawing. Press **Put the selected device here** or, for example, **Put 3 selected devices here**. With nothing selected the button says **Put devices here**. Or choose the place under **Place** in the inspector.
- **Racks**: choose the place, then **Bring a rack here**. What is in the rack is there too, unless a device has a place of its own.

The rack designer shows your [rooms](rack-areas.md) with their racks. You can make rooms there, drag racks from one to another, and delete or merge rooms. A room in which only devices of the diagram stand does not show there.

**Here** lists what stands in the place. Click something to go to it, or the cross to take it out.

## Use locations you wrote in words

**Location in words** is plain text on a device, such as `Head office`. Imports fill it in. If you have such text, the panel offers **Turn written locations into places**. NexMap makes a site for each and puts the devices in it. The words stay as they are. One undo takes it all back.

## What places are good for

- **Colour by site** and **Colour by location** show who is where: see [Views, colours and styles](views-and-colours.md).
- [The overview](views-and-colours.md#see-the-sites-as-cards) shows each site as a card, and opens one by itself.
- [Tidy by site](arranging.md#tidy-a-large-network-by-site) puts each site together on the drawing.
- A PDF can have [a page for each site](export.md#a-page-for-each-site).
- [Labels](rack-labels.md) print the full path, also as a QR code.
- The cable schedule gives both ends in full.
- Racks stand in their [rooms](rack-areas.md), on screen and on every rack drawing.
- [Racks](tables.md) lists each rack with its place.

## Places and zones

A **place** is a fact about a device. A [zone](notes-and-zones.md#draw-a-zone) is only a shape on the drawing. Putting a device inside a zone does not give it a place. A place draws no zone, unless you ask for one with [Tidy by site](arranging.md#tidy-a-large-network-by-site). Use whichever you need, or both.
