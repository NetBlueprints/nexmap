# Print labels

NexMap makes labels for cables, devices and patch panels from what your design says, on sheets or on tape.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/labels-dark.webp"><img src="images/labels-light.webp" alt="The export window with a sheet of cable labels, each with a colour stripe, both ends and a QR code"></picture>

## Make labels

1. Select devices to label only those, or nothing for all of them.
2. Run **Make labels**, or choose **Labels** in the inspector or in **Export**.
3. Choose what to label:
   - **Cables**: one label for each end of each cable.
   - **Devices**: one for each device.
   - **Ports**: one for each front port of your patch panels.
4. **Include** takes all racks, one [room](rack-areas.md) or one rack.
5. Choose the **Stock** you print on.
6. Choose **Save as...** and print the PDF.

> [!WARNING]
> Print at 100%, not "fit to page". Otherwise the labels do not line up. Try it on plain paper first, and hold it against a sheet.

A label says only what somebody has said. The colour stays off while every cable has the one that NexMap uses for its kind, and the kind stays off until you choose it for the cable. An estimated length has **about** before it.

## Number the cables

A label is only as good as the number on it. NexMap can give one to many cables at once, by a pattern:

1. For all cables, open the list below the racks. For some, choose them in the list or on the racks with <kbd>Ctrl</kbd> or <kbd>Shift</kbd> held (<kbd>Cmd</kbd> on a Mac).
2. On the list choose **Change all**, then **Number them**. On the racks, right-click a selected cable and choose **Number them…**. The command is **Number the cables**.
3. Take one of the examples, or type your own pattern. Words in braces are filled in for each cable.
4. Look through the list, and choose **Write**. One **Undo** takes it all back.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/number-cables-dark.webp"><img src="images/number-cables-light.webp" alt="The window with a pattern, and a list of cables with the label each has now and the one it would get"></picture>

| Part | Gives |
| --- | --- |
| `{panel}` and `{port}` | The patch panel and its port, such as PP-01 and 07 |
| `{from}` and `{from-port}` | The device and the port at the first end |
| `{to}` and `{to-port}` | The same for the second end |
| `{rack}` | The rack the panel is in |
| `{number:001}` | Counts up from 001, and passes over numbers that are taken. `{number:101}` starts at 101 |

- A cable that has a label keeps it, unless you tick it.
- A cable that has no such part, such as one without a patch panel, stays as it is, and the list says why. Number those with another pattern afterwards.
- If two cables would get the same label, NexMap names them. A cable in front of a panel and the one behind it do, by `{panel}-{port}`. Whether that is what you want is up to you.

The project remembers the pattern for the next time. Later changes to the design do not change the labels.

## Where labels come from

Cables and ports come from the [rack designer](rack-cabling.md). Without racks, you can still label devices.

[<picture><source media="(prefers-color-scheme: dark)" srcset="images/film-labels-and-lists-dark.webp"><img src="images/film-labels-and-lists-light.webp" alt="Film, no sound: the list of cables, the list of what to buy, and a label for one end of a cable"></picture>](https://nexmap.xyz/docs/desktop/rack-labels/#film-labels-and-lists)

## Stock

| Sheet | Size |
| --- | --- |
| Avery L7651 | 38.1 x 21.2 mm, 65 on A4 |
| Avery L7160 | 63.5 x 38.1 mm, 21 on A4 |
| Avery L7159 | 63.5 x 33.9 mm, 24 on A4 |
| Avery L4731 | 25.4 x 10 mm, 189 on A4 |
| Avery 5160 | 2 5/8 x 1 in, 30 on Letter |
| Avery 5163 | 4 x 2 in, 10 on Letter |
| Avery 5167 | 1 3/4 x 1/2 in, 80 on Letter |

For label printers there is 9 mm tape, 12 mm tape, 18 mm tape and 24 mm tape. Each label is as long as its text needs.

**My own sheet** is for any other. Measure it with a ruler, and fill in the page, how many labels go across and down, their width and height, the distance from the page's edge to the first label, and the gaps between them.

## What stands on them

Under **Print on it**, switch each part on or off.

| Label | Parts |
| --- | --- |
| Cable | Cable label, This end, Far end, Note of the port, Colour, Length, Kind and module, Rack and unit |
| Device | Make and model, Asset tag, Rack and unit |
| Port | Panel, Where it goes, Unused ports, Rack and unit |

**QR code** adds a code with the full path, such as `HQ/28/RK001/SW01/Gi1/0/13`. It is plain text and not a web link, so any phone reads it without a connection. Paths begin with your [places](places.md), if you have them.

**Logo** puts the project's [logo](logo.md) at the right of each label that has room for it. A wide one goes beside the shorter lines, at the top or the bottom if need be. It is off until you want it, and is offered only if the project has a logo.

**Colour** writes the colour of a cable. While all cables have the colours NexMap gives them, the names are left out, as the real ones may look different. The stripe is as in the drawing. A length that NexMap estimated says so: **about 3 m, estimated**.

If a label is small, the least important lines are dropped from the end. NexMap never makes up a number: a cable without a label has no heading.

## Labels round a cable

**How it goes on** has two choices for cable labels:

- **Flat**: an ordinary label.
- **Flag**: it folds round the cable, with the text on both faces and a blank strip in the middle. Say how thick the **Cable** is, and NexMap leaves the right space.

## Use a sheet that is part used

Click the first free label in the preview, or move with the arrow keys. The places before it stay empty, and later sheets start at the top. NexMap says which label is the next free one afterwards.

**Copies of each** prints more of every label.

If the print lands slightly off, measure by how much. Then set **Move right** and **Move down** in tenths of a millimetre.
