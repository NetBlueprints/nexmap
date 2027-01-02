# VLANs

A VLAN splits one physical network into separate ones, such as staff and guests on the same switches. Each has a number from 1 to 4094.

## Name your VLANs

1. Open **VLANs** below the drawing.
2. Choose **Add a VLAN**. It gets the next round number.
3. Click the number or the name to change it. Notes are optional.
4. Under **May reach**, you can say where its devices get to, such as `SERVERS, internet` or `nothing`. `THINGS (Home Assistant)` means only that. NexMap does not check it against your firewall. The [sheet](sheet.md) shows it, and works out who is let in.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/vlans-dark.webp"><img src="images/vlans-light.webp" alt="The VLANs panel: four VLANs with their colours, names, and how many links and ports use each"></picture>

The square in front of a VLAN is its colour. Click it to choose another. **Used by** counts the links, ports and subnets that name it. The cross removes the VLAN from the list, and leaves the links and ports as they are.

If you give a VLAN another number and something still uses the old one, a line under it says so: "3 links and 2 ports still use 20". **Take them along** changes them all in one step, subnets and Wi-Fi networks too. **Leave them** keeps them as they are. If another VLAN has the old number as well, NexMap only tells you, and **All right** closes the line, because it cannot know which of the two is meant. If another one has the new number already, it names that VLAN first: **Take them along** then makes one of the two.

Lists such as "10, 20-22", "20 - 22" or "20 to 22" on a link are changed with it, and say the same VLANs as before. Where a text cannot be read for certain, such as "22-20", NexMap leaves it alone and tells you to change it by hand.

You can use a number without adding it here. The drawing then shows it as VLAN 30 instead of 30 Guests.

## Say which VLANs a link carries

Select a link. Under **VLANs** in the inspector, click a VLAN to switch it on or off, or type a list:

```
10, 20, 30-39
```

"30 - 39" and "30 to 39" are read too.

| Field | Meaning |
| --- | --- |
| **Mode** Access | One VLAN, to an ordinary device. |
| **Mode** Trunk | Several VLANs at once, usually between switches. NexMap chooses this when you switch on a second VLAN. |
| **Native VLAN** | The one VLAN a trunk carries without a number. Both ends must agree. |

You can select many links and change them together. With only devices selected, the inspector shows **Links between them**.

**One line for each VLAN** draws the link as parallel lines, each in its VLAN's colour. It is also in the link's right-click menu.

## Say which VLAN a port is on

In a device's **Ports**, type the VLAN's number in the row. If the port carries more, open its details and list them under **Tagged VLANs**. The port of a switch then decides which subnet an address for the device behind it comes from.

## Give a subnet its VLAN

Type the number in the **VLAN** column of the [IP plan](addressing.md). That ties addresses and VLANs together:

- New addresses come from a subnet of the right VLAN.
- [Rules](rules.md) such as `every camera is on VLAN 30` know which subnets they mean.
- The [starter configurations](device-configs.md) give VLAN interfaces an address.

## See them on the drawing

**Colour by**, then **VLAN**, colours devices and links, each VLAN in the colour it has in the list. If something carries several VLANs, it gets the first one's colour, and a strip shows the others. See [Colour by what matters](views-and-colours.md#colour-by-what-matters).

## What NexMap checks

- Two VLANs with one number, and numbers outside 1 to 4094.
- Trunks that do not say what they carry, and access links with several VLANs.
- Links in one port channel that disagree.
- On a [path](health-and-tests.md#check-a-path), a VLAN that changes with no router in between.

[Every finding explained](findings.md) says what to do about each. **Renumber copies** keeps the first of two VLANs with one number and gives the others the next free one. It never gives out VLAN 1 or 1002 to 1005, because switches keep those for themselves.
