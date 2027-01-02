# Add and describe devices

A device is anything on your network: a router, a camera, a cloud service. NexMap has 91 types, listed in [Every type of device](device-types.md). On a Mac, press <kbd>Cmd</kbd> where this page says <kbd>Ctrl</kbd>.

## Add a device

There are four ways:

- Drag it from the library onto the drawing.
- Click it in the library. It goes to the free place nearest to the middle of the view.
- Double-click an empty place and type its name. It goes right there. Or press <kbd>A</kbd> for **Add a device**, and it goes where there is room.
- Press <kbd>Ctrl</kbd>+<kbd>K</kbd> and type, such as `add switch`. If one device is selected, the new one is joined to it.

A device you drag stays exactly where you let go. In every other way it covers no device, name or note, so several added one after another stand side by side. If there is no room left in sight, it goes beside, and the view follows.

New devices are named by type and number, or by your own [naming rule](rules.md#name-devices-by-a-pattern).

## Choose a look

A camera can be a bullet, a dome, a turret or a fisheye. These are its **looks**. A look changes how a device is drawn and nothing else.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/looks-dark.webp"><img src="images/looks-light.webp" alt="The library with the looks of a switch open: 24-port, small desktop, 48-port, fibre, stack, chassis and rail-mount"></picture>

- In the library, click the small arrow on a type to see its looks. Drag or click the one you want.
- Search for a look by name, such as `dome`.
- For a device you have already, choose another under **Look** in the inspector. It works for several devices of one type at once.

NexMap remembers the look you last chose for each type. For some looks the inspector offers to add the usual ports and height, such as **Add 24 ports and set 1U**. It only fills in what is empty.

## Describe a device

Select it. The inspector shows what NexMap knows, in sections. Click a section's name to open or close it.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/device-dark.webp"><img src="images/device-light.webp" alt="A firewall is selected. The inspector shows its name, type, looks, hardware, address and ports"></picture>

| Section | Field | What it is for |
| --- | --- | --- |
| Identity | **Name** | Shown under the device and in every list. |
| | **Type**, **Look** | What it is, and how it is drawn. Type part of the name, such as **rou**, to find a type. |
| | **Hardware** | Models NexMap knows. Choosing one fills in the rest. |
| | **Vendor**, **Model** | Who makes it. The vendor also decides the [starter configuration](device-configs.md). |
| | **Role** | What it is for, such as `core` or `guest`. [Rules](rules.md) go by it. |
| Network | **Management address** | The address you reach it at. **Suggest** takes the next free one. |
| Ports | | See [below](#ports). |
| System and hardware | **Name in the network**, **System** | Such as `vault.lan` and Debian 13. |
| | **Inside it** | A line for each thing: `32 GB DDR5`, `2x 2 TB NVMe`. |
| | **Storage** | What it keeps data on: `Volume 1, RAID 5, 33 TB`. For servers and storage. |
| | **Wi-Fi networks** | `Guests on VISITORS`, the name and its VLAN. For what gives Wi-Fi. |
| Connections | | Its links. Click one to select it. |
| Appearance | **Icon size**, **Name position** | How large it is drawn, and where its name stands. |
| | **Layer**, **Locked in place** | See [Select, align and tidy](arranging.md). |
| Rack | **Rack**, **Lowest unit** | Which rack it is in, and where. |
| Asset | **Status** | Planned, Active, Under maintenance or Taken out of use. **Not set** counts as in use. |
| | **Serial number**, **Asset tag**, **Owner**, **Warranty ends** | For whoever looks after it. Write a date as `2027-03-31`. |
| Place | **Place**, **Location in words** | Where it stands: see [Places](places.md). |
| Description and notes | **Description**, **Notes** | Formatted text, and plain text. |

At the top are **Starter config** and **Labels**. **Whereabouts** is there too when that view is available. Below them stand the findings about this device. Click one to go to the field it is about. **Rules** says which rules it breaks and which depend on it.

If the notes plainly say something that has a field of its own, such as `16 GB`, the section offers it. **Keep** moves it there. Nothing is taken by itself.

If something you type cannot be right, such as `10.0.0.300`, the field says what it expects.

## Ports

Ports are optional. Add them to record speeds, VLANs and addresses, and to [cable a rack](rack-cabling.md).

1. In **Ports**, choose the plus to add one. Type its name, speed, VLAN and address in the row.
2. Click the arrow at its end for the rest: **Media**, such as RJ45, SFP+ or LC, and which **Face** it is on. NexMap goes by it for [what fits what](rack-cabling.md#what-fits-what).
3. **Suggest an address** takes the next free address that suits the port.

**Where it leads** shows everything along the cable: from this port, through patch panels, to the device at the end. If there is only a line on the diagram, and it ends at a patch panel, it says where the cables go on to from there, and so does the documentation you export. The button beside it copies the port's full path, such as `HQ/28/RK001/SW01/Gi1/0/13`.

A patch panel's ports pass straight through from front to rear. **Wire every port through to the rear** pairs them all up. **Remove this port** takes its cables too. Links stay, and keep its name in words.

For power supplies, cards and ports as they sit on the front and the back, choose **Ports and parts**: see [Ports and parts of a device](rack-ports.md). It works for any device, in a rack or not.

## Network, rack or both

A design with racks holds a lot that is no part of the network: blank panels, shelves, power strips. **Belongs**, under **Place** in the inspector, says where a device belongs.

| Choice | What it means |
| --- | --- |
| **Automatic** | NexMap works it out, and says how it came out |
| **On the network** | It belongs on the diagram |
| **Only in the rack** | It needs no links, so having none is no finding |
| **Both: network and rack** | It belongs on the diagram and in a rack, as one device |

Worked out, these are only in the rack: patch panels, cable managers, blank panels, shelves, and UPS units and power strips without an address. Everything else belongs on the network, and in both when it is in a rack.

Select several devices to change them together. The rack designer has the same choice under **Asset**. It only says what a device is for: nothing is moved or deleted. [Hide rack-only gear](views-and-colours.md#hide-gear-that-is-only-in-the-rack) if it is in the way.

## Change several devices at once

Select them, and the inspector shows the fields they share. A field says **They differ** when their values are not the same. What you type goes to all of them.

## Copy, rename and delete

Copies go beside the original, or near the pointer when you paste, where they cover nothing.

| To | Do this |
| --- | --- |
| Rename | Double-click it, or press <kbd>F2</kbd> |
| Duplicate | <kbd>Ctrl</kbd>+<kbd>D</kbd> |
| Copy, cut and paste, also into another project | <kbd>Ctrl</kbd>+<kbd>C</kbd>, <kbd>Ctrl</kbd>+<kbd>X</kbd>, <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| Delete | <kbd>Delete</kbd> |
| See what else you can do | Right-click it |

If the other project is open in a second NexMap window, devices and links are pasted, without their ports, and without notes and zones.

Something locked is not deleted. If a [rule](rules.md) rests on what you delete, NexMap shows you first.

**Add a backup beside it** puts a second device next to the one you chose, joined to the same neighbours. It gets no address or ports, because those belong to one device.
