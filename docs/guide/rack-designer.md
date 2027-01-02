# Put a rack together

Plan a rack before you lift anything: what goes where, whether it fits, how it is powered and how it is cabled. On a Mac, press <kbd>Cmd</kbd> where this page says <kbd>Ctrl</kbd>, and <kbd>Option</kbd> for <kbd>Alt</kbd>.

[<picture><source media="(prefers-color-scheme: dark)" srcset="images/film-fill-a-rack-dark.webp"><img src="images/film-fill-a-rack-light.webp" alt="Film, no sound: an empty cabinet for the wall is filled with a firewall, a patch panel, a switch, a server and a UPS"></picture>](https://nexmap.xyz/docs/desktop/rack-designer/#film-fill-a-rack)

## Start a rack design

A rack design needs no network diagram. It is a project of its own, with its own checks, drawings and lists.

1. Choose **New project**, then **Rack design**. Or run **New rack design**.
2. Pick an empty rack or a ready-made design.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/startracks-dark.webp"><img src="images/startracks-light.webp" alt="The window New rack design: empty racks drawn at their true sizes, and ready-made designs with their cables below"></picture>

Empty ones are a **Floor cabinet**, an **Open frame** or a **Wall cabinet** in several heights, and an **Empty room** with four floor cabinets. Under **Flat against a wall** is a **Vertical bracket** of 1 to 6 units: see [Vertical brackets](rack-areas.md#vertical-brackets). A **Wall frame** and other heights are under **Kind** later, and when you [add a rack](#add-a-rack).

| Ready-made | What is in it |
| --- | --- |
| Home lab | One 6U cabinet for the wall, cabled |
| Small office wall rack | 15U with two switches, a firewall and Wi-Fi |
| Edge site | 12U for a shop or a branch, with a spare way out |
| Server room rack | 24U with hosts, storage and two UPS units |
| Data centre row | Four 42U racks in one room: one for the network, three for servers |

The [complete racks](rack-gear.md#complete-racks) are there too. **In several rooms** has whole sites, such as an office with a cabinet on each floor: see [Rooms, and racks on a wall](rack-areas.md).

## The two designers

The middle of the bar at the very top says which designer you are in. A design that is only racks says **Rack design**, and has **Add a network diagram** beside it. Until you choose that, nothing in the rack designer is about a diagram.

In a project with both sides, **Diagram** and **Racks** change between them. The two share one design: gear you put in a rack can go on the diagram, and devices you drew can go in a rack. The commands are **Go to the racks** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>R</kbd>) and **Go to the diagram** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>D</kbd>).

A project opens on the side you used last. If only one side has something on it, it opens there.

## The rack designer

<picture><source media="(prefers-color-scheme: dark)" srcset="images/racks-dark.webp"><img src="images/racks-light.webp" alt="Four racks side by side: gear library on the left, the racks with their cables in the middle, and details of one rack on the right"></picture>

| Part | What it is for |
| --- | --- |
| **Row**, **Single**, **3D** | All racks, one rack, or [the room in 3D](rack-3d.md). **One rack or the whole row** is <kbd>V</kbd>. |
| **Front**, **Rear** | **See the other side** is <kbd>F</kbd>. |
| **No colours** | Colour the gear by status, by owner or by power feed. |
| Two small buttons | **Show or hide names** (<kbd>N</kbd>) and **Show or hide cables** (<kbd>C</kbd>) |
| **If a feed fails** | See [Power](rack-power.md). |
| Buttons at the bottom right | Lists, the cable tool, the ports from lists, [the key of the cables](rack-cabling.md#the-key), notes, and the zoom |
| **Find in the racks** | <kbd>/</kbd> |
| Tabs | One for each rack, after its [room](rack-areas.md), and a plus to add one. The pin makes a new room, and the table shows all rooms. Space, power and weight are at the right. |
| Library | Gear to put in, and gear that has no place yet. |
| Name, **Save**, **Export** | Click the name to rename the project. A dot beside it means that there are changes not saved yet. |
| **Details**, **Suggestions** | What is chosen, and [what to do next](rack-checks.md). |

In a narrow window, such as half of a screen, the colours, names, cables, feeds and the search are in the menu with three dots.

## Add a rack

If you go to the racks with devices drawn and no rack yet, the empty racks come first. Pick one, and the devices that belong in a rack wait under **Unplaced gear**.

1. Choose the plus beside the tabs. The command is **Add a rack** (<kbd>Shift</kbd>+<kbd>A</kbd>).
2. **Room** says where it goes, **How many** adds several at once, and **Name** is what the first is called.
3. Pick an empty rack, or a complete one that is close to yours.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/racktemplates-dark.webp"><img src="images/racktemplates-light.webp" alt="The window Add a rack: the room, how many and the name at the top, then empty racks, eight ready-made ones and seven sites with racks in several rooms"></picture>

[Racks, gear and ready-made racks](rack-gear.md) lists them all. Their gear has a real front and back, with power supplies, cards and a management port.

With nothing selected, the details show the rack itself. You can change its name, kind, height, depth and notes, and give it a **Power cap** and a **Weight cap**. A rack never gets lower than the gear in it. The arrows move it along the row, as <kbd>Alt</kbd>+<kbd>Left</kbd> and <kbd>Alt</kbd>+<kbd>Right</kbd> do.

**Where it is** says whether it stands **On the floor** or hangs **On a wall**, and in which room. See [Rooms, and racks on a wall](rack-areas.md).

## Put gear in

1. Click a kind of gear in the library, or drag it.
2. The slots where it fits light up. Click one.

NexMap says where it will go. If something is in the way, it says what, and offers the nearest free slot. <kbd>H</kbd> puts something in at half width while you are placing it. <kbd>Enter</kbd> puts it down and <kbd>Esc</kbd> calls it off.

Power strips and vertical cable managers hang on the side rails and take no units. Strips go on the rear, so NexMap turns the rack round for you.

### Paste a parts list

Have a quote or an order? Copy it and choose **Paste a parts list**. Write one item on each line:

```
2x 48-port switch
PowerEdge R750
UPS 3000VA
2 x PDU 32A 230V
```

The names of the library count as they are: `Patch panel (48) x 2` is two panels with 48 ports each.

Rows from a spreadsheet work too, with the item or the number first. Copy the headings along when there are more columns: NexMap takes what stands below **Qty**, **Item**, **Make** and **Model**, in any order, and nothing below the others. Without headings, `patch panel, 24` is one panel with 24 ports, because ports are often written that way. `1U server, 12` is twelve servers.

NexMap shows what it understands before anything goes in. **Not used** below an item names the words and numbers it made nothing of, so you see a quantity it did not take. Ports, PoE, the size of a UPS (in VA or watts) and the height decide which size is taken. If the library has no such size, NexMap takes the nearest, with an amber dot and **A guess** below it. Check the figures of such an item, and type what a UPS of another size gives. Heavy gear goes at the bottom and patching at the top. Lines it does not know are listed, not guessed at. It takes up to 100 of one item, and 2,000 lines.

## Move, copy and remove

| To | Do this |
| --- | --- |
| Choose gear | Click it, or use the arrow keys. <kbd>Shift</kbd> adds more. |
| **Select everything** | <kbd>Ctrl</kbd>+<kbd>A</kbd> |
| Move it | Drag it, also to another rack, or press <kbd>Alt</kbd>+<kbd>Up</kbd> or <kbd>Alt</kbd>+<kbd>Down</kbd> |
| **Copy gear or the rack** | <kbd>Ctrl</kbd>+<kbd>C</kbd>, with its cables |
| **Paste into the rack** | <kbd>Ctrl</kbd>+<kbd>V</kbd>, also into another project |
| **Duplicate gear or the rack** | <kbd>Ctrl</kbd>+<kbd>D</kbd> |
| **Clone this rack** | Another rack like it, with its gear, cables and notes |
| **Take out of the rack** (**Take out** in the details) | <kbd>U</kbd>. It waits under **Unplaced gear** |
| Delete it | <kbd>Delete</kbd> |

A copy gets new names. Addresses, serial numbers and asset tags stay with the original. With nothing selected, copying and duplicating take the whole rack.

Click a rack's name to choose the rack itself, for example to delete it. Hold <kbd>Shift</kbd> or <kbd>Ctrl</kbd> to [choose several](rack-areas.md#move-racks-from-room-to-room). The right mouse button has a menu for gear, racks and rooms.

Deleting a rack does not delete its gear. That waits under **Unplaced gear**, as do devices you drew that could go in a rack. A phone, a camera or a printer is not among them, but [a cable can go to it](rack-cabling.md#to-something-outside-the-racks).

The bin beside a device there deletes the device itself. If it is on the diagram too, NexMap first says so, with the number of its links, and asks. Leave a device in the list if it is only not meant for a rack.

## Replace gear

The switch is too small, or gives no PoE? Choose it and press **Replace…** at the end of its details. Take another from the list, and NexMap says what happens before anything changes:

- The name, the place, the cables, the links, the VLANs, the notes and the status stay.
- Ports of the same name stay the same ones. The others go to the next port that fits, and you see their new names.
- What has no port that fits is named. Those cables are taken out. Links stay, and name no port there.
- The make, model, serial and asset tag go, as they belong to the old one.

Gear that is too tall for the place does not go in, and the list says why. One **Undo** brings the old one back.

## Describe gear

<picture><source media="(prefers-color-scheme: dark)" srcset="images/rackdevice-dark.webp"><img src="images/rackdevice-light.webp" alt="One switch is chosen in a rack. The details show its make, model, placement, power feeds and what happens if a feed fails"></picture>

- **Fill in from a known model** gives height, power, weight and depth for 34 common models.
- **Placement** sets the lowest unit, the height, the front or rear, and full or half width.
- **Hardware** has the weight, depth and airflow. NexMap uses the depth to see whether front and rear gear fit in one unit.
- **Asset** has the owner, asset tag, serial number, warranty and status. With several devices chosen, **Asset tags, counting from** numbers them all: `A-0100`, `A-0101` and so on.

Units are counted from 1 at the bottom. A device's place reads like U20, or U20-U21 for something 2U high.

## Put rack gear on the diagram

A design that is only racks has **Add a network diagram** at the very top. The empty drawing then offers **Put your rack gear on it**.

In a project with both sides, a line at the bottom says when the racks hold gear that the diagram lacks. Choose **Preview**, or **Add rack gear to the diagram**. NexMap adds the gear beside what you have drawn, joined the way it is cabled. No device already drawn moves. A link whose cable goes to the new gear by now moves with it, and no second one is drawn. Power strips, patch panels and cable managers stay in the rack. If you put a patch panel on the diagram yourself, cables that end at it become links to it.

For one device, whatever it is, select it in the rack and choose **Put on the diagram** in the inspector. It is still the same device, now in both places. **Belongs**, also in the inspector, says [where a device belongs](devices.md#network-rack-or-both).

The other way round, set **Rack** in the diagram's inspector. Or place the device from **Unplaced gear**.

## Next

- [Rooms, and racks on a wall](rack-areas.md)
- [Cable a rack](rack-cabling.md)
- [Power](rack-power.md)
- [Notes, lists and drawings](rack-handoff.md)
