# Export

Take a design with you as a picture, document, list or package. On a Mac, press <kbd>Cmd</kbd> where this page says <kbd>Ctrl</kbd>.

1. Choose **Export**, or press <kbd>Ctrl</kbd>+<kbd>E</kbd>.
2. Choose what you want on the left. The middle shows what the file will hold.
3. Set the choices on the right.
4. Choose **Save as...** For large things the button says **Make and save...** You can go on working while NexMap makes them.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/export-dark.webp"><img src="images/export-light.webp" alt="The export window: the kinds of export on the left, a preview of a diagram, and its choices on the right"></picture>

**Include** cuts it down to what you had selected, or to one rack, room, floor or site with everything in it. Nothing is exported anywhere but to the file you choose.

What a switch leaves out is [not in the file](what-a-file-holds.md) either, also [without names](what-a-file-holds.md#without-names).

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
| **Addresses** | On or off: the address of each device under its name. See [Addresses on a drawing](#addresses-on-a-drawing). |
| **Weak points** | Marks single points of failure |
| **Size** | 1 to 4 times, for PNG and JPG |

Things on hidden layers are left out of every drawing. If there are some, the window says how many, and **Things on hidden layers** puts them in. The [Sheet](sheet.md) and Lifelines go by everything there is, so devices on hidden layers are in them too, and the window says how many. An SVG file that you put on the diagram goes whole into an exported SVG or web page, also what is covered in it. A picture is at most 16,384 pixels on a side. If you ask for more, NexMap makes it smaller and says so.

#### Addresses on a drawing

**Addresses** is there for everything that draws the diagram: pictures, PDF, blueprint, the interactive page, the documentation and the handoff package. At first it matches [the screen](settings.md). NexMap remembers your choice on this computer. It goes with **Names and labels**, and is not offered if no device has an address. If you switch names off, they stay off for this project until you close NexMap.

Switched off, no address is in the file. In an interactive page an address within a name or a text becomes "[address]".

The documentation and the handoff package are made of lists, which have the addresses either way, and so has the project file. There the switch is called **Addresses on the drawing**.

### Rack drawing

Every rack from the front and the back, as PDF, PNG or SVG. **The back**, **Patch cables** and **Names** can be left out. A key names the [kinds of cable](rack-cabling.md#kinds-of-cable) that are drawn. Notes, title blocks and legends come along. A cable that goes from the front of one device to the back of another is on both sides, and ends in a ring where it goes through. Cables between racks are only in the cable list. Racks on a wall hang at their height when there are several, and one drawn alone hangs nearer the floor, so that it is larger. Racks in rooms come [room by room](rack-areas.md#print-it). **Include** takes one room or one rack only.

### Lifelines

What runs on your machines, once you have [written it down](services.md).

| Choice | Values |
| --- | --- |
| **File type** | PDF, PNG or SVG. A PDF of a large design has everything on the first page, then pages for each place that can be read, then a list of the services, and what to start first after a power cut. |
| **Arranged** | [By machine or by need](services.md#by-machine-or-by-need) |
| **Background** | White, Dark or None, for a picture |
| **Names** | Off, each thing says only what kind it is. Names of machines, services and people, addresses, ports, places, your own pictures and your logo are left out, and so is the list. |

### Floor plan

[Where things stand](whereabouts.md), floor by floor, with the name of the floor, the day, a scale bar and a legend that counts each kind of thing. It is offered once the project has a floor.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/exportfloor-dark.webp"><img src="images/exportfloor-light.webp" alt="The export window with a floor on paper: its name and the day at the top, and a scale bar and a legend under it"></picture>

Choose which floors, and what is on them: everything, or only the access points and cameras for an electrician. See [Give a floor to somebody](floor-plans.md#give-a-floor-to-somebody).

## Document

### Sheet

The whole design on [one page](sheet.md) that somebody understands who has never seen it: networks, ports, devices, what runs on them, and what stops. For the door of the rack, or for whoever comes after you.

| Choice | Values |
| --- | --- |
| **File type** | PDF, PNG or SVG. A PDF has all pages in one file. If there are several, a picture shows the first. |
| **Laid out for** | A3, A4 or Letter, with the number of pages that each takes. The type stays as large, so a smaller paper takes more. It begins with A4 if one page of it is enough. |
| **Background** | White or Dark, for a picture |

It always has names and addresses. For someone who must not see them, use a [safe copy](passwords.md#save-a-safe-copy).

### PDF

For printing or sending. Choose the **Paper** (A4, A3 or Letter), **Landscape** or **Portrait**, and the **Pages**:

- **Whatever reads best**: one page while the names can be read, and more if not.
- **One page**.
- **Sheets with an index**: overlapping sheets, and a page that shows which is where.
- **A page for each zone**. If you have no zones, a page for each site.
- **Overview and a page for each site**. If you have buildings, floors or rooms, you can choose those too.
- **Overview and a page for each saved view**. A device that is in several [views](views-and-colours.md#keep-a-view) goes on the page of the closest one. A view does not say how large its window was, so NexMap goes by a usual one.

The preview shows each page. Turn them with the arrows below it, or with <kbd>Left</kbd> and <kbd>Right</kbd> once an arrow has the keyboard. Under the title it says how large names will be on paper. Under 6 points they are too small to read. NexMap then says so, and **Show it** goes to such a page. Larger paper helps, and so does splitting more finely.

Names in Latin and Cyrillic letters are text in the file, so they can be searched and copied. Greek, Arabic, Hebrew, Chinese, Japanese, Korean and other scripts are drawn as shapes, and so are names with emoji in them. They look right, but most readers cannot find or copy them. That goes for every PDF that NexMap makes.

**Draw gear that is only in a rack** does not change lists. The documentation and the handoff package have such gear either way. Hiding it on the screen makes no difference to a file.

#### A page for each site

The first page is the overview: a card for each site with its page number, and the links between them. Then each site has a page with its name, its own drawing and what the marks mean. Every device on the diagram is on exactly one of these pages. Devices in no site share the last, **Without a place**.

A blue number beside a device marks links that lead to another page. The list on the page, or on the next, says for each number where the link goes and on which page.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/pages-dark.webp"><img src="images/pages-light.webp" alt="The export window with the page of one site: its drawing, blue numbers beside devices, and the text that names print at 6 points"></picture>

If your design has [rules](rules.md), they follow with whether each is met, broken, or matches no device. If you export only a part, the rules about other things are left out, and NexMap says how many.

### Interactive page

One web page that anyone can open, pan, zoom and search, without NexMap and without a connection. Click a device to see its address, model and links. Switch **Addresses** off, and no address is in the file. **Names and labels** and **Names when clicked** are [explained here](what-a-file-holds.md#without-names). Serial numbers, notes and prices are not in it, and neither is what to do [if something goes wrong](sheet.md#if-something-goes-wrong): the page is made to be passed around, and telephone numbers are not.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/phone-dark.webp"><img src="images/phone-light.webp" alt="The page on a phone, three times: the top of the sheet, a search that finds a service and the machine it runs on, and a list where ten services are struck through because the file server is off"></picture>

The page also has the [sheet](sheet.md) in one column, and shows it first on a phone. Find a name, an address or a port at the top. Tap anything, and then **What stops without it?** to see on the same page what goes with it, and in which order to bring it back. It all works without a connection. Print it from the browser and you get what you see, in colour and without the buttons: the drawing on one page, or the sheet in three columns. Without any names, or if you export only a part, the sheet is left out.

### Documentation

The design in writing, with the [sheet](#sheet), inventory, services, outages, restart order, addresses, ports, racks, rules, findings and notes. Inventory goes by the [floor](whereabouts.md), the set place or the words on the device, in that order. The room table lists cables to other rooms and cables to devices outside the racks in separate columns. The document is called as-built once no device is planned. Save it as a printable web page or Markdown.

### Install packet

Each rack drawing, by [room](rack-areas.md#print-it), then cables, power cords and parts with tick boxes. It follows [Materials](rack-handoff.md#drawings-to-print) for what to bring, what is in stock and what is there. Set **There already** in the export window. Save as PDF or PNG. Several PNG pages come in a ZIP.

## Data

### Lines that look like passwords

If your design holds lines that look like passwords, the export window says how many, and where, and can show all of them. They are left out of the file, whatever you export, unless you switch **Keep them in this export** on. Your project stays as it is. Pictures, parts lists and labels leave out device notes, so the window says nothing about them there. What you write in the export window itself, such as what to do if something goes wrong, is looked at while you type, and everything once more before a file is written. If that finds something new, NexMap shows it first, and nothing is saved yet. Look at it, then save again. It looks as closely as for an import, so an ordinary line may be among them. If the project has a password of its own, the project file in a package goes along whole, with those lines in it. NexMap [cannot recognise every one](privacy.md#passwords-in-a-design), so look a page over before you share it.

### Lists for a spreadsheet

These are CSV files. The preview shows only the first columns, so **Columns** names all that are in the file. There, leave out owners, serial numbers, prices or notes for somebody who should not have them. NexMap remembers it.

| List | Rows |
| --- | --- |
| **Devices** | Every device with all its details. `location` holds the words as typed, and `place` at the end where it stands, or else the place that was set. An [import](import-spreadsheets.md#places) reads both. |
| **Links** | Every connection |
| **Ports** | Every port with its device, connector, module, speed, VLAN, address, side and part. It can be [imported](import-spreadsheets.md#ports) again. |
| **Rules** | Every rule, whether it holds or matches no device, and what breaks it |
| **Cables** | Every patch cable with both ends, their racks and rooms, colour, label, length, kind, modules and feed. `length_estimated` marks estimates. The heading says `length_m` or `length_ft`, by your [settings](settings.md#canvas). |
| **Power cords** | Which device plugs into which outlet, and whether that cord is drawn or planned |
| **Power strips** | The load on every strip and UPS |
| **Services** | Every service with its machine, address, ports, needs, backup and all else that is [written down](services.md#what-the-next-person-has-to-know) |
| **Parts list** | [What to order](rack-handoff.md#what-to-order): gear, modules and cables |

A list of one rack or room has its name in the file name.

### Typed list

The whole network as a text file, a line for each thing. Read it, change it, and [type it in again](typing.md#take-it-out-again).

A cell that a spreadsheet would run as a formula gets a quote mark in front, so that opening a list is safe. So does a part of a cell after a semicolon, a tab or a line break, because some spreadsheets begin a new cell there. NexMap takes the marks away again when you import the list.

## For the gear

- **Device configs**: see [Starter configurations](device-configs.md).
- **Labels**: see [Labels](rack-labels.md).

## Whole project

### Handoff package

Everything in one ZIP. A design that is only racks comes without the diagram and the links. Otherwise it is the project file, the diagram as SVG, PNG and PDF, the [sheet](#sheet) as PDF, the documentation, the lists, and a report of the checks. If something runs on your machines, it adds the plan as SVG and PDF and the list of services. Without **Names and labels** the sheet is left out. For racks it adds the drawing, the install packet, the rack lists and the [rooms](rack-areas.md). If things stand on [floors](whereabouts.md), it adds a PDF of all floors, and the project file has only the part of each page that a floor shows. What is covered or hidden on that part can be brought back from the project file. **Starter configs** can be left out. **Prices, stock and buying notes** go along only if you switch them on. [Lines you added](rack-handoff.md#stock-spares-and-lines-of-your-own) stay, with their notes only if buying notes go along.

> [!WARNING]
> Anyone with the package can open everything in it. If your project has a password, only the project file in it stays protected. That one goes along as it is, with prices, stock, buying notes and the whole page under each floor, also what you cropped away. The window says so, and that notes and cameras go along. **Make a safe copy instead** is beside it.

### Safe copy

The same design without its identity: see [Save a safe copy](passwords.md#save-a-safe-copy).

## While a large file is made

Choose **Leave it to run** and carry on. A card at the edge of the window shows how far it is, and says when it is done. While the export window is open, a finished file waits: its card is there when you close the window. **Show in folder** takes you to the file. **Stop** throws it away.

A note at the bottom says where a file went. It goes by itself, or stays until you open another window if there is something to know about the file.

If a file could not be saved, the message says why. NexMap never replaces a file that it did not ask you about.

## Your logo on it

If the project has a [logo](logo.md), it stands on every export that has a page or a picture. Switch **Logo** off to leave it out. NexMap remembers that. Without names it is left out too.

## Your name on it

Your name stands on blueprints, PDFs, documentation and install packets. Change it or take it out under [You and your library](settings.md#you-and-your-library).
