# Import a spreadsheet

Take the Excel workbook as it is (`.xlsx`), save any other sheet as CSV, or copy the rows and paste them. One of the first lines has to name the columns. A title, a date or an empty line above it is passed over. Then choose **Import**: see [Import](import.md). An empty drawing has a button for it: **Bring in a spreadsheet**.

From a workbook, NexMap reads the first sheet that holds such a table. If there are others, choose another under **The sheet**. A cell that spans several rows can supply a value to each of them. For devices named in a shared cell, NexMap reads one device. Save an older `.xls` or a workbook with a password as CSV in Excel first.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/importtable-dark.webp"><img src="images/importtable-light.webp" alt="A table being imported: which column holds what on the left, and the devices it would add on the right"></picture>

## Match the columns

NexMap guesses what the rows are and which column holds what. Correct it on the left:

- **Each row is one of your**: Devices, Links, Ports, Cables, Subnets, VLANs or Services. For the last, see [Import a table of services](import-services.md).
- **The names of the columns are in**: the line that NexMap took for the headings. If it is the wrong one, choose another.
- **Match the columns**: choose the column for each field, or **None**. A sample from the column stands under it.

A line at the top, and one at the bottom, says which columns are not used, such as "1 column is not used: Colour". They are not lost from your file. They are only not brought in. If one of them matters, match it to a field.

[<picture><source media="(prefers-color-scheme: dark)" srcset="images/film-bring-in-a-list-dark.webp"><img src="images/film-bring-in-a-list-light.webp" alt="Film, no sound: rows copied from a spreadsheet become seven devices and six links, laid out in rows"></picture>](https://nexmap.xyz/docs/desktop/import-spreadsheets/#film-bring-in-a-list)

A column with a title such as **Password** is not brought in. If something else in a cell looks like a password, it is left out and named with its row. Tick it to keep it.

## Devices

```csv
Name,Type,Vendor,Model,Role,Location,Management IP,Notes,Look
core-1,switch,Example,E9300,core,Head office,10.20.0.2,Main room,48-port
fw-1,firewall,Example,E80,edge,Head office,10.20.0.1,,
yard-1,camera,Example,V2,cctv,Yard,10.20.30.11,Faces the gate,dome
```

| Field | Columns it finds by itself |
| --- | --- |
| **Name** (needed) | name, device, device name, hostname, host, asset name, computer name. If none of them is there: item, product, article, and beside a quantity also description. |
| **Type** | type, device type, device role, role, kind, asset type |
| **Vendor** | vendor, manufacturer, make, brand |
| **Model** | model, model number, model no, model name, make/model. From **Make/Model**, the first word becomes the vendor. |
| **Role** | role, device role, function |
| **Location** | location, site, building, floor, room, rack. With a column each for the building, the floor and the room, all of them go in, as "Head Office, First, Closet 1F". |
| **Place** | place. One of your [places](places.md), by its name or its path, such as "Head office/First/Closet 1F". |
| **Management IP** | management ip, mgmt ip, management address, mgmt address, ip, ip address, primary ip, IPv4, IP-Adresse, adresse ip. A column **Address** or **Host** too, if it holds IP addresses. The one for management comes first. |
| **Notes** | notes, description, comment, remarks |
| **Look** | look, form, form factor, variant |
| **Status** | status, state, lifecycle. `Planned`, `Active`, `Maintenance` and `Decommissioned` are read. |
| **Serial number** | serial, serial number, serial no, s/n, service tag |
| **Asset tag** | asset tag, asset, asset number, inventory number |
| **Owner** | owner, owned by, used by, user, assigned to, checked out to, person. NexMap leaves **User** out if the table has a column like **Password** or **Login**, or if **User** has a name like `admin`. |
| **Warranty ends** | warranty expiry, warranty ends, warranty |
| **Quantity** | qty, quantity, count, amount, pcs, pieces |

A list of parts with **Item** and **Qty** works as well. A row that asks for three adds three devices, "Server 1" to "Server 3", and up to 100 for one row. Without a column for the type, NexMap takes it from the name of the item where it knows it. A quantity that is not a whole number, such as `1.5`, `-3` or `two`, adds one device, and NexMap says so at the row and above the list of columns. After the import, the note counts what your design has gained. To put such a list in a rack, use [Paste a parts list](rack-designer.md).

NexMap knows the usual names of the columns in lists from NetBox, Snipe-IT, GLPI and PRTG, in English. Columns that it does not know are named above the table, and you can match them by hand. In a list from NetBox, **Role** is the type and **Type** the model.

Rows without a name are skipped. Notes count the rows as your sheet does, with the headings. NexMap says at each row what to look at before you import:

- **A name that is in your design already** counts as a conflict and is not ticked. Tick it to add it as a second device of that name.
- **An address that is in your design already**, or **a name or an address that stands twice in the table**, is said in amber beside the row. The row stays ticked, as many sites use the same addresses. Untick what you don't want twice.

Into an empty design, a list of a dozen devices or more comes in order: each site stands by itself with a zone round it, if the list says where things are. The line at the bottom says how many zones that will be. When the links come afterwards, everything is arranged in rows under the way in. What you have moved yourself by then stays where it is.

### Places

**Location** is only words. **Place** puts a device in one of the [places](places.md) of your project, and the list of devices that NexMap exports has it as its last column. So you can export that list, change `place` in a spreadsheet, and bring it in again. A device that is in no place yet goes there. For one that is somewhere else you see both places, and tick it if it is to move. What is in a rack stays with its rack, and what stands on a floor plan stays there until you move it, so for that only the written place changes. NexMap makes no places from a table: it names those that it does not know, and a new device keeps the words.

## Links

Import the devices first. A link goes by the names of its devices.

```csv
Source,Source port,Target,Target port,Type,Bandwidth,VLAN,Mode,Name
core-1,Gi1/0/1,fw-1,Gi0/2,copper,1G,"10,20",trunk,Uplink
```

| Field | Columns it finds by itself |
| --- | --- |
| **From device** (needed) | source, from, a, src, from device, device a |
| **From port** | source interface, source port, from port, a port, local port, port |
| **To device** (needed) | target, to, b, dst, destination, to device, device b, connected to, uplink |
| **To port** | target interface, target port, to port, b port, remote port, or a second port |
| **Link type** | type, link type, media, cable |
| **Bandwidth** | bandwidth, speed, rate |
| **VLAN** | vlan, vlans, vlan id, allowed vlans, tagged vlans |
| **Native VLAN** | native vlan, native, untagged vlan |
| **Mode** | mode, port mode, switchport mode. Only `access` and `trunk` are read. |
| **Port-channel** | lacp, lag, port channel, channel group, bundle |
| **Circuit ID** | circuit id, circuit |
| **Name** | name, link, link name |

Does your list of devices have a column such as **Connected to**? Import the same list a second time and choose **Links** under **Each row is one of your**. Each device is then linked to what stands there.

If a name matches no device, or more than one, the row is skipped and listed under **Left out**.

If two ports a link names are in your design, the link uses them. If some of those pairs take [something in between](rack-cabling.md#something-in-between), NexMap asks once for each case before it imports, and says how many links it is about.

## Ports

Import the devices first. The interface list that NetBox exports as CSV works as it is.

```csv
Device,Port,Connector,Module,Speed,VLAN,Side,Notes
core-1,Te1/1/1,SFP+,SFP-10G-SR,10G,,front,To the roof
core-1,Gi1/0/1,RJ45,,1G,10,front,To the firewall
fw-1,Gi0/2,RJ45,,1G,10,front,
fw-1,Te0/1,SFP+,SFP-10G-SR,10G,,front,
```

| Field | Columns it finds by itself |
| --- | --- |
| **Device** (needed) | device, device name, host, hostname, switch |
| **Port** (needed) | port, interface, port name, interface name, name |
| **Connector** | connector, type, port type, interface type, plug, form factor. Words such as `RJ45`, `SFP+`, `LC` and `C14 inlet`, and NetBox's, such as `10gbase-x-sfpp`. |
| **Module** | module, transceiver, optic, sfp, module type. Standards such as `10GBASE-SR` and part names such as `SFP-10G-LR`. |
| **Speed** | speed, bandwidth, rate |
| **VLAN** | vlan, access vlan, untagged vlan, native vlan |
| **Address** | address, ip, ip address |
| **Side** | side, face. `front` or `rear`. |
| **Notes** | notes, description, comment, label |

A port the device has already gets what is blank filled in. If the table says something else than your design, that is a **Conflict**, and is not ticked. Virtual ports, bridges and bundles are left out, for no cable goes into one.

## Rack cables

Import the devices first. A cable goes by the device and the port at both ends.

If your devices do not have these ports yet, NexMap asks which you want, in one press:

- **Take them as links**: each row becomes a line on the diagram. It keeps the port numbers, and they stand on the [sheet](sheet.md) and its page for the phone too.
- **Make the ports**: the devices get the ports in the list, and the cables go into them. Choose this for racks.

```csv
From device,From port,To device,To port,Kind,Length,Label,Colour
core-1,Gi1/0/1,fw-1,Gi0/2,Cat 6A,2 m,C-0001,blue
core-1,Te1/1/1,fw-1,Te0/1,OM4,3 m,C-0002,
```

<picture><source media="(prefers-color-scheme: dark)" srcset="images/importcables-dark.webp"><img src="images/importcables-light.webp" alt="A list of cables being imported: three rows that become cables with both ends, kind, length and label, and two rows that are left out with the reason"></picture>

| Field | Columns it finds by itself |
| --- | --- |
| **From device** (needed) | from device, from, device a, side a device, source, a |
| **From port** | from port, termination a, side a name, a port, port a, source port, port |
| **To device** (needed) | to device, to, device b, side b device, target, b |
| **To port** | to port, termination b, side b name, b port, port b, target port, or a second port |
| **Kind** | kind, cable type, type, cable, media. Words such as `Cat 6A`, `OM4`, `DAC` and `power`. If blank, the ports tell. |
| **Label** | label, cable label, name |
| **Length** | length, cable length, length m, length ft. `3 m`, `50 cm` and `10 ft` are read. A plain number goes by the heading, or else is in metres. |
| **Unit of length** | length unit, unit. `m` or `ft`. |
| **Colour** | colour, color, cable colour. A name such as `blue`, or `#2563eb`. If blank, the cable gets the colour of its kind. |
| **Notes** | notes, note, comment, comments, remark, remarks |

An end may also be in one column, such as `core-1:Gi1/0/1`. The **Cables** list that NexMap exports is written like that, and can be read again.

The heading for a length, a colour or a cable type tells NexMap that the rows are cables. If it takes them for links, choose **Cables**.

A row is skipped, and listed under **Left out**, if there is no such device or port, if the port has a cable already, or if the two plugs can never fit. For ports that take [something in between](rack-cabling.md#something-in-between), NexMap asks once for each case, as it does for links.

## Subnets and VLANs

```csv
Subnet,Name,Gateway,VLAN,Zone,Notes
10.20.0.0/24,Office,10.20.0.1,10,Inside,Staff only
```

A heading of `range`, `cidr`, `subnet` or `prefix` tells NexMap that a table is about subnets. For any other, choose the kind and the column yourself.

| Table | Fields |
| --- | --- |
| Subnets | **Range** (needed), **Name**, **Gateway**, **VLAN**, **Zone**, **Notes** |
| VLANs | **VLAN** (needed: the number), **Name**, **Zone**, **Notes** |

```csv
VLAN ID,Name,Notes
10,Staff,
30,Cameras,No way to the internet
```

## Words for types

The **Type** column takes the name of a type, such as `Access point`, `Power strip` or `Transfer switch`, in any case and with or without spaces. You can put the look in with it: `dome camera`. Shorthands such as `fw`, `sw`, `srv` and `nvr` work too, and so do the words that [Paste a parts list](rack-designer.md) knows, such as `Core switch` or `Rack server`. In the library on the diagram or a floor, search for “strip”, “PDU” or “transfer” to add that gear. A `Tablet` is a smartphone with the look of a tablet, and `every tablet` in a [rule](rules.md) finds it.

Every name you see on the screen is understood, and so is every name in an export, although a few differ: a **Desktop** is a `PC` in files, an **Internet provider** is an `ISP`, and a plain **Device** is a `Node`.

A type that NexMap does not know becomes a plain device, and is listed under **Worth knowing**. Change it later in the inspector.

> [!TIP]
> Not sure how to set out a table? Export **Devices** or **Links** from any project, and use that file as a pattern. What NexMap exports, it can read again.
