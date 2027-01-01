# The sheet: your whole design on one page

Press **Sheet** at the top, or run **See it as a sheet** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>2</kbd>). Your whole design is then one page that somebody understands who has never seen it. Print it and hang it on the door of the rack, or give it to whoever comes after you. It draws itself from what you have written down, and there is nothing to arrange. On a Mac, press <kbd>Cmd</kbd> where this page says <kbd>Ctrl</kbd>.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/sheet-dark.webp"><img src="images/sheet-light.webp" alt="A small lab as one sheet: five networks on top, the router, the switch with its ports, below each port what is plugged into it, the services of two machines with their addresses, and a list of addresses at the left"></picture>

[<picture><source media="(prefers-color-scheme: dark)" srcset="images/film-a-whole-network-on-one-page-dark.webp"><img src="images/film-a-whole-network-on-one-page-light.webp" alt="Film, no sound: a list is typed and pasted, and becomes a sheet with ports, devices and services. The file server is clicked, and what stops without it turns red"></picture>](https://nexmap.xyz/docs/desktop/sheet/#film-a-whole-network-on-one-page)

## How to read it

| Where | What is there |
| --- | --- |
| On top | The networks, each with its colour, number and addresses, what it may reach and who is let in |
| At the left | What comes from outside, what outsiders can reach, a list to find an address in, and a key |
| In the middle | The router, then the switches with their ports. Each device hangs under the port it is plugged into. Its place is where it stands on a floor plan, or else what you set. |
| Inside a machine | What runs on it, by network and by kind, with name, address and what it needs. Then its processor, memory and disks, and the shares on its storage with who uses them. Where a page has no room for what services need, it says so at its foot. |
| Below the machines | The UPS, what is plugged into it as far as somebody has said so, and what a power cut would do |
| At the foot | **If it stops**: what takes the most with it. "Cut off" means that it has no way to the internet or the rest any more. If nothing takes much by itself, it says which pair, rack or feed does. Where something is [not known](what-stops.md#when-it-is-not-known), it says of how many things, and why: "3 stop, 1 not known". If that is open for a device that is not in the row, it says **as far as is known**. Gear that has no power in its rack is named here too, with the reason, and so is how much is planned or out of use and not counted. |

- The colour of a cable is its network. Stripes mean that several share it, and a thicker cable is faster.
- **open** beside a service means that it is reached from the internet, and **inside** that only those inside can.
- `.200` is the end of an address. The start stands above it.
- Where a cable cannot go straight, words at both ends say where it goes.
- Without a line to the internet the sheet begins at your firewall or router, and else at the switch that most goes through. **Add it** beside the page draws the line.
- Something that you have not written down is left out, or says in grey that it is not written down. NexMap does not guess.

If the sheet lacks something, add it to the design. The details of a machine have its **System**, what is **Inside it** and its **Storage**, and those of a service from where it is reached. [Typing it as a list](typing.md) is the quickest. The number of a port may stand in the ports of a device or only on a link. The first lines of the notes of a VLAN, a device or a service stand on it too, so write there what everybody may read.

## If something goes wrong

At the left the sheet says **If something goes wrong**: what the notes of your router and of the battery (UPS) say to do. If they say nothing, an empty line asks for it. Click it and write what to do and whom to call, such as "Restart the box, wait five minutes, then call the shop on the corner". What you have written is always on the first page, whole and in your own lines, however many pages there are: the notes from the line on that says what to do. A long text takes the room of other things, which then move to the next page. Only one that is longer than a page continues on page 2, and the first page says so. The empty line is left out where the page has no room for it. You can write it in the export window too, beside the sheet, before you print it. What stands in that field counts without <kbd>Enter</kbd>: it is taken over when you save the file, and also when you close the window. **Undo** takes it back.

## A design from a template

Some templates come with example addresses. **Take the example's addresses out**, beside the page and in the export window, removes them from the design in one step, so that nobody prints addresses that are not yours. What you have changed yourself stays.

## Small and large designs

A home with a handful of devices fills the page with large type. The more there is, the smaller the type, down to a size that can still be read. If one page is not enough, the first shows the whole. Under **What is where** it has a card for each place, with what stands and runs there and what stops without it. Racks stand in their rows, as they do in the hall. Then comes a page for each place or switch, and a list from A to Z.

- Things that are alike are counted, such as 24 telephones on one switch. Press them to see their names.
- <kbd>Page Down</kbd> and <kbd>Page Up</kbd> turn the page.
- In a narrow window the sheet is laid out for A4, so that you can read it.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/sheetoffice-dark.webp"><img src="images/sheetoffice-light.webp" alt="The first page for an office with three hundred devices: its networks, two core switches, and a card for each switch that counts what is plugged into it"></picture>

## Look closer and ask

- Click anything to see what it needs, what needs it, and where it is drawn. On the keyboard, use the arrows and <kbd>Enter</kbd>.
- **Find anything here** (<kbd>Ctrl</kbd>+<kbd>F</kbd>) takes a name or an address. <kbd>Enter</kbd> goes to the next one found.
- Hold <kbd>Ctrl</kbd> and scroll to go closer, or press <kbd>+</kbd> and <kbd>-</kbd>. <kbd>F</kbd> makes it as wide as the window.
- **What stops without it?** (<kbd>W</kbd>) marks it on the same page. What stops is red and struck through. What still runs but cannot be reached is red only. The line on top says it in words, also if the network [falls into parts](what-stops.md#cut-off-without-internet-and-in-parts). **Put it back**, or <kbd>Esc</kbd>, ends it.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/sheetstops-dark.webp"><img src="images/sheetstops-light.webp" alt="The same sheet without the file server: it and nine services are red and struck through, and a line on top says what to start first afterwards"></picture>

To change something, press **Change it in the plan**. The sheet follows at once.

## On paper

**Export** offers the sheet first when you come from here: as PDF, PNG or SVG, laid out for A3, A4 or Letter. See [Export](export.md#sheet). It is made for A3, and a home usually fits on A4. NexMap then chooses A4 for you. The smallest type on it is 6 points, which is as small as on a map. On A4 it has the same type and more pages.
