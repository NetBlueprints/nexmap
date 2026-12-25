# NexText: a network as lines of text

NexText is a design written as text, one device or link on each line. It is the quickest way to type in many devices, and to change many at once.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/text-dark.webp"><img src="images/text-light.webp" alt="The Text panel: a design as lines of text on the left, and a short reminder of how to write it on the right"></picture>

## Edit a design as text

1. Open **Text** below the drawing. The command is **Edit as text**.
2. Change what you like. A word at the top says **The same as the drawing** or what your text would change.
3. Choose **Apply to the drawing**.

Nothing changes until you apply it. If the text removes something, NexMap lists it first, and the button says **Remove these and apply**. Applying is one step to undo, and the design from before is kept as a [version](versions.md).

**Start again from the drawing** throws your text away. If the drawing changes while you type, NexMap says that your text is out of date.

What text cannot say stays as it was: positions, ports, rack places, notes and zones. Locked devices, and those on locked layers, stay even when you delete their line.

## An example

```nextext
# A small office
isp "Fibre line"
firewall FW-1 vendor=Example ip=10.20.0.1
switch SW-1 look=rack-48 role=access ip=10.20.0.2
ap "AP Lobby" look=ceiling location="Ground floor"
camera Yard-1 look=dome

"Fibre line" - FW-1 bandwidth=1G circuit=EX-1042
FW-1 - SW-1 vlan=10,20 mode=trunk
SW-1 -> "AP Lobby" vlan=20
SW-1 -> Yard-1 vlan=10 mode=access

subnet 10.20.0.0/24 name=Office gateway=10.20.0.1 vlan=10
vlan 10 name=Staff
vlan 20 name=Guests
```

## The rules

- One thing on each line. Empty lines do not matter.
- `#` starts a comment, which NexMap does not read.
- Put quotes round anything with a space: `"AP Lobby"`. Also round a name that is one of the two words `subnet` and `vlan`.
- Inside quotes, write `\"` for a quote, `\\` for a backslash and `\n` for a new line.
- Details follow as `key=value`, in any order, with no space round the `=`.

### Devices

`type name details`. The type is a word such as `router`, `switch` or `pc`. [Every type of device](device-types.md) lists the words, and the looks. The name is what links refer to.

If two devices have the same name, the second gets a handle such as `web~2`, with `name=web` for what is shown.

| Detail | Meaning |
| --- | --- |
| `look=` | How it is drawn, such as `dome` |
| `vendor=`, `model=` | Maker and model |
| `role=` | What it is for |
| `ip=`, also `mgmt=` or `managementip=` | Management address |
| `location=`, also `loc=` | Location in words |
| `notes=` | Notes |
| `name=` | The name shown, if the first word is a handle |
| `fill=` | Read from older text and kept, but not shown |

Any other detail on a device or link, such as `rack-key=12`, is kept in the file. The app does not show it.

### Links

`one - other details`. The sign between them says which arrows the link has.

| Sign | Arrows |
| --- | --- |
| `-` or `--` | None |
| `->` | At the second device |
| `<-` | At the first device |
| `<->` | At both |

| Detail | Meaning |
| --- | --- |
| `vlan=` | VLANs, such as `10` or `10,20,30-39` |
| `bandwidth=`, also `bw=` | Speed |
| `mode=` | `access` or `trunk` |
| `type=` | Such as `fibre` |
| `native=` | Native VLAN |
| `lacp=` | Port channel |
| `circuit=` | The provider's number for the line |
| `name=` | Its label |

A link may name a device that no line declares. NexMap then adds it as a plain device, and says so.

### Subnets and VLANs

`subnet range details` and `vlan number details`.

| Detail | On | Meaning |
| --- | --- | --- |
| `name=` | Both | Its name |
| `gateway=`, also `gw=` | Subnet | Its gateway |
| `vlan=` | Subnet | Its VLAN's number |
| `zone=` | Both | A word for the zone it belongs to |
| `color=`, also `colour=` | VLAN | Its colour, such as `#2a6fd6` |

## When a line cannot be read

The panel says which line, and why. While a line has an error, you cannot apply the text. Otherwise the thing on that line would count as deleted. A warning does not stop you: it says that something was read, but perhaps not as you meant.

The longest text NexMap reads is 5 MB. After 500 problems it stops looking for more.

> [!TIP]
> You can write NexText anywhere, or have a script make it, and paste it into the panel. Into an empty project, that makes a whole design at once.
