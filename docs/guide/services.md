# Lifelines: what runs on your machines

A diagram shows how machines are joined. **Lifelines** is the third side of a project, and shows what they are for: which services run where, what each one needs, and who uses it. NexMap then works out what stops when something fails. You can see it as a **Plan** to work in, as a [Sheet](#the-whole-design-as-a-sheet) to read and hand over, or as [Rooms](#the-same-as-rooms) to show. On a Mac, press <kbd>Cmd</kbd> where this page says <kbd>Ctrl</kbd>.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/services-dark.webp"><img src="images/services-light.webp" alt="An office by machine: teams at the top, two hosts with their virtual machines and services, a file server, what runs on the internet, and the batteries and the line below them"></picture>

## Begin

In an open project, choose **+ Lifelines** in the bar at the very top. The command is **Go to what runs here** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>M</kbd>). Or choose it under **New project**, which **New project of what runs** opens at once. The machines you have drawn or put in racks are there already. If you have none, add them from **Machines** in the library, or begin with the home or the office that NexMap offers. An **Internet line** and a **UPS** stand under the machines. To say what hangs on one, draw a line from it with the joining tool (<kbd>J</kbd>).

You need not write down everything. What you leave open is listed under **Not written down yet** when nothing is chosen.

> [!TIP]
> If you never want to see this side, switch off **What runs on the machines** in the [settings](settings.md#canvas). Projects that have services keep it.

## Add a service

1. Choose a machine.
2. Choose **Add** at the top, or run **Add a service** (<kbd>A</kbd>).
3. Type two letters of its name, or what it does, such as photos or backup. Press <kbd>Enter</kbd> to take the first.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/servicesadd-dark.webp"><img src="images/servicesadd-light.webp" alt="Gitea was just added to a virtual machine. The details suggest its ports, a database to join and a backup, each with Keep and a cross"></picture>

NexMap knows a few hundred services: the ports they usually answer on, and what they usually need. It suggests these at the top of the details. **Keep** or **Join** takes one, the cross leaves it out, and **Accept all** takes the lot. Nothing counts until you do.

You can also drag a service from the library onto a machine. It can run on another service too: a container on Docker, Docker on a virtual machine, that on a host. If yours is not in the list, choose **Make it yourself** at the end, and give it a [picture of your own](#pictures-of-your-own).

### Which outlet it is in

Choose a machine and press **Plugged into** to say which UPS or power strip it is on. If the ports of that UPS are written down as outlets, NexMap asks which one. You can leave that open with <kbd>Esc</kbd>.

A device with a link of the type `PoE` takes its power from the switch at the other end, and stops with it. Access points, cameras and telephones do so without being told.

### Where it runs

Drag a service to another machine to move it. With the keyboard, **Move to another machine** is <kbd>M</kbd>. What runs on it goes along, and what it needs stays as it is.

**Moves to, when that is gone** says where a service starts again if its host fails, as in a cluster.

**Show where the machine is drawn** goes to it on the diagram or in its rack. **Rename** (<kbd>F2</kbd>), **Copy**, **Paste** and **Make another like it** (<kbd>Ctrl</kbd>+<kbd>D</kbd>) do what they say. A copy keeps its needs.

## Say what it needs

A website needs its database. A database needs its machine, and that needs power. NexMap knows the last part from your racks and links. You say the first.

1. Choose the service.
2. Choose the plus beside **Needs**, and pick what it cannot do without.

Or choose the joining tool, **Say that one thing needs another** (<kbd>J</kbd>), and draw a line from one to the other. Between two machines it draws a cable, on the diagram too.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/servicesneeds-dark.webp"><img src="images/servicesneeds-light.webp" alt="Nextcloud is chosen. Lines go to what it needs and to who uses it, the rest is faint, and the details list both"></picture>

The three dots beside a need have more:

| Choice | Meaning |
| --- | --- |
| **Add one that will do as well** | Either is enough, such as two DNS servers. |
| **It goes on without** | It is worse without it, but it does not stop. |
| **Two of these have to be there** | For a cluster that needs more than one. |
| **Say what it is for** | A word or two, such as database or sign-in. |

If something it needed is deleted, the need stays, marked as missing, until you say what does it now.

## Say who uses it

**Add people**, or **People** in the library, adds a team or one person. Say how many they are and what they use. Then NexMap can say who notices when something stops. **Works at** and **In the team** join a person to a computer and to a team.

## What stops if…?

Choose something and then **What stops without it?**, or run **What stops if…?** (<kbd>W</kbd>). Hold <kbd>Shift</kbd> and press more to ask about several at once.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/servicesstops-dark.webp"><img src="images/servicesstops-light.webp" alt="The wall sockets are off. After 25 minutes the battery is empty and 41 more services stop. The details say who notices, and what would help"></picture>

- What stops turns red, and so does the way there.
- **When** says what stops at once and what stops when a battery is empty. Press a line to see that moment.
- **Who notices** says for each team what they miss.
- **What would help** has one piece of advice.
- **Bring back in this order** is for afterwards: each comes after what it needs.

**Put it back**, or <kbd>Esc</kbd>, ends it. Asking changes nothing in the design.

With nothing chosen, **What carries the most** lists what takes the most with it. That is where a spare is worth its money.

> [!NOTE]
> The answer is as good as what is written down. A need that nobody has noted is not in it. How long a battery lasts is an estimate from its size and load.

## By machine or by need

At the top you can turn the plan. **By machine** has each machine as a frame with what runs in it. **By need** goes from the people at the left to the power at the right. The command is **By machine or by need** (<kbd>N</kbd>).

<picture><source media="(prefers-color-scheme: dark)" srcset="images/servicesbyneed-dark.webp"><img src="images/servicesbyneed-light.webp" alt="The same office by need: people, what they use, what that needs, where it runs, and power, in columns joined by lines"></picture>

**Find anything here** (<kbd>Ctrl</kbd>+<kbd>F</kbd>) looks through names, addresses and ports. **Show or hide the library** and **Show or hide the details** make room.

## The whole design as a sheet

Press **Sheet** at the top, or run **See it as a sheet** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>2</kbd>). Your whole design is then one page that somebody understands who has never seen it. Print it and hang it on the door of the rack, or give it to whoever comes after you. It draws itself from what you have written down, and there is nothing to arrange.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/sheet-dark.webp"><img src="images/sheet-light.webp" alt="A small lab as one sheet: five networks on top, the router, the switch with its ports, below each port what is plugged into it, the services of two machines with their addresses, and a list of addresses at the left"></picture>

### How to read it

| Where | What is there |
| --- | --- |
| On top | The networks, each with its colour, number and addresses |
| At the left | What comes from outside, a list to find an address in, and a key |
| In the middle | The router, then the switches with their ports. Each device hangs under the port it is plugged into. |
| Inside a machine | What runs on it, by network and by kind, with name, address and what it needs |
| Below the machines | The UPS, what is plugged into it, and what a power cut would do |
| At the foot | **If it stops**: what takes the most with it |

- The colour of a cable is its network. Stripes mean that several share it, and a thicker cable is faster.
- `.200` is the end of an address. The start stands above it.
- Where a cable cannot go straight, words at both ends say where it goes.
- Something that you have not written down is left out, or says in grey that it is not written down. NexMap does not guess.

If the sheet lacks something, add it to the design. The first lines of the notes of a VLAN, a device or a service stand on it too, so write there what everybody may read.

### Small and large designs

A home with a handful of devices fills the page with large type. The more there is, the smaller the type, down to a size that can still be read. If one page is not enough, the first shows the whole, and then comes a page for each place or switch, and a list from A to Z.

- Things that are alike are counted, such as 24 telephones on one switch. Press them to see their names.
- <kbd>Page Down</kbd> and <kbd>Page Up</kbd> turn the page.
- In a narrow window the sheet is laid out for A4, so that you can read it.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/sheetoffice-dark.webp"><img src="images/sheetoffice-light.webp" alt="The first page for an office with three hundred devices: its networks, two core switches, and a card for each switch that counts what is plugged into it"></picture>

### Look closer and ask

- Click anything to see what it needs, what needs it, and where it is drawn. On the keyboard, use the arrows and <kbd>Enter</kbd>.
- **Find anything here** (<kbd>Ctrl</kbd>+<kbd>F</kbd>) takes a name or an address. <kbd>Enter</kbd> goes to the next one found.
- Hold <kbd>Ctrl</kbd> and scroll to go closer, or press <kbd>+</kbd> and <kbd>-</kbd>. <kbd>F</kbd> makes it as wide as the window.
- **What stops without it?** (<kbd>W</kbd>) marks it on the same page. What stops is red and struck through. What still runs but cannot be reached is red only. **Put it back**, or <kbd>Esc</kbd>, ends it.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/sheetstops-dark.webp"><img src="images/sheetstops-light.webp" alt="The same sheet without the file server: it and nine services are red and struck through, and a line on top says what to start first afterwards"></picture>

To change something, press **Change it in the plan**. The sheet follows at once.

### On paper

**Export** offers the sheet first when you come from here: as PDF, PNG or SVG, laid out for A3, A4 or Letter. See [Export](export.md#sheet). It is made for A3. The smallest type on it is 6 points, which is as small as on a map. On A4 it has the same type and more pages.

## The same as rooms

Press **Rooms** at the top, or run **See it as rooms** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>3</kbd>). Your design becomes a house: its places are rooms, its racks and machines stand in them, and what runs on a machine stands on a shelf beside it. It is for showing somebody who does not read plans what hangs on what.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/rooms-dark.webp"><img src="images/rooms-light.webp" alt="A home as rooms: two people on a sofa, one at a desk, one on a bench outside, a small rack on the wall, and the services of the server on a shelf"></picture>

Under **Let life happen** something goes wrong: the cat finds the power strip, a digger meets the fibre, or the power goes out. You are offered only what can happen to this design. Without a power strip there is no cat, and in an office it is the cleaner.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/roomscat-dark.webp"><img src="images/roomscat-light.webp" alt="The cat lies on the power strip. The server and the PC are dark, four people are listed with what they cannot do, and NexMap suggests to put the server on the UPS"></picture>

- Click a machine or a cable to pull its plug. Click it again to put it back. On the keyboard, <kbd>Right</kbd> goes to the next machine and <kbd>U</kbd> pulls the plug.
- **Put everything back**, or <kbd>Esc</kbd>, does what it says.
- **What would help** may offer to try something. That changes nothing until you choose **Keep it in the design**.
- Right-click a machine to go to it in the plan. **See it as a plan** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>1</kbd>) goes back.
- Scroll to go closer. In a rack you can read the names and see the ports.
- The loudspeaker at the top turns the sounds of the rooms off, and leaves the others.

Four rooms are shown at a time, in two rows with a corridor if they are large. If you have more, choose which beside **Rooms**. NexMap furnishes a room by its name and by what stands there. Machines without a [place](places.md) get a room of their own. If a room holds more than can be drawn, its name says how much more there is.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/roomsoffice-dark.webp"><img src="images/roomsoffice-light.webp" alt="An office when the power is out: a reception, desks and a server room with one rack. The UPS shows thirteen minutes, and shelves show what still runs"></picture>

What stops is worked out as in the plan, from the same design. Only the furniture is made up.

## What the next person has to know

The details of a service have a place for what is usually in one person's head:

- **Address**, **Network** and **Port**. Without an address of its own, it has that of its host.
- **Looked after by**: who to ask.
- **Its data**, **Kept on** and **Backed up by**. NexMap says when data is kept and nothing copies it.
- **How to start it**, version, status and notes.

> [!WARNING]
> Do not write passwords here. Anyone who gets the project can read them, and a password manager keeps them better.

## Read a Docker Compose file

Run **Paste a Compose file**, or choose **Compose file** in the library, and paste the text, choose the file or drop it.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/servicescompose-dark.webp"><img src="images/servicescompose-light.webp" alt="A Compose file was read: four services with their ports and needs, each with a box to tick, and the machine they run on"></picture>

NexMap shows what it found before anything is added. Untick what you do not want, and say what they run on. Passwords, keys and other settings in the file are neither read nor kept.

## Pictures of your own

NexMap has a symbol of its own for every kind of service. The logos of the makers are not in it, as they belong to them. Press the symbol in the details to put a picture from your computer there: PNG, JPG, WebP or SVG. It is kept in this project and goes nowhere else. Use one you have the right to use.

## Delete something

**Delete** removes what is chosen. What runs on it goes with it, so NexMap says first what that is, and asks. The same is true if you delete a machine on the diagram or in the racks. **Undo** brings everything back.

## Print it and hand it over

**Export** has the [sheet](#the-whole-design-as-a-sheet), a picture and a PDF of the plan, and a list of the services: see [Export](export.md#lifelines). Without names it says only what kind of thing runs where.

## Product names

The names of products are there so that you can find them. They belong to their owners. NexMap has nothing to do with these companies and projects, and none of them supports it.
