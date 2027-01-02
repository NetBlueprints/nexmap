# Failures and paths

What happens if this switch dies? Can the camera reach the recorder? NexMap answers from what you drew.

[<picture><source media="(prefers-color-scheme: dark)" srcset="images/film-what-if-it-fails-dark.webp"><img src="images/film-what-if-it-fails-light.webp" alt="Film, no sound: a switch is switched off in a test, and the five devices behind it go dark"></picture>](https://nexmap.xyz/docs/desktop/health-and-tests/#film-what-if-it-fails)

## Stress test

1. Choose **Test** over the drawing. The command is **Stress test**.
2. Click a device to fail it. Everything that loses its way out goes red, spreading from where it began.
3. Click more devices to fail them too. Click one again to bring it back.
4. Choose **Done**, or press <kbd>Esc</kbd>.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/stress-dark.webp"><img src="images/stress-light.webp" alt="One switch has failed. Eight devices are cut off, and the bar below says so in words"></picture>

Nothing in the design changes. The bar says what the failure does, such as *8 devices isolated: no path to the network*. If traffic takes another way instead, it says how many backup links are in use, and the drawing shows the detour.

**Reach to** decides what counts as connected:

- **Any exit** is any way out of the network. That is the internet if you drew it, or else a carrier's cloud, or else your routers and firewalls. A load balancer counts only where there is none of those. If you drew none of all these, what counts is staying joined to the larger part of the network. When an internet line is drawn, modems and ONTs do not count as ways out on their own. Satellite terminals and cellular routers [can be a second way out](what-stops.md#a-second-way-to-the-internet). If an answer rests on that, or on a VPN, the bar and Health say so.
- A device: whatever can still reach that one, such as a server.

Under **Any exit**, what stands [at a provider](what-stops.md#cut-off-without-internet-and-in-parts), such as a managed database or a cloud subnet, is not counted as isolated. It runs on there, whatever fails at your end. If it loses its path to you, the bar says so beside the number: *3 more at a provider are not counted*. With **Reach to** a device, everything that no longer reaches it is counted.

**Restore all** brings everything back.

## The soundness score

Open **Health** below the drawing. **Topology soundness** is a number from 0 to 100. The inspector shows it too.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/health-dark.webp"><img src="images/health-light.webp" alt="The Health panel: the soundness score, what lowers it, and a question about two devices"></picture>

The score starts at 100. A device that cuts off all others when it fails takes 25, and one that cuts off half of them takes half that. A service that stops with it counts like a device. A port channel that disagrees takes 5, and separate pieces take 10.

So your only firewall costs far more than a switch with two desks on it.

A **single point of failure** is a device whose loss cuts others off from every way out, as the stress test measures it. The rule **No single point of failure**, the marks on an export and **Add a backup** go by the same list. Your provider and other clouds are not on it, because they are outside your design: a second provider is a decision, not a drawing. The stress test shows what happens without one.

What stands at a provider does not count as cut off here either, as in the stress test.

The findings below the score go by the diagram. If your racks join two devices that the diagram does not, also over a patch panel, they say *as drawn on the diagram*.

The score and the number of single points also go by what [Lifelines](what-stops.md) knows: services, power, and cables that are only in the racks. Then Health adds a sentence, such as *Lifelines knows more than the links on the diagram: SRV-01 takes 15 services with it*. So 100 means that no device takes several others with it, as far as your design says. The first page of the [documentation](export.md) goes by the same.

Where your design leaves something open, Health and the first page say so: *Whether 4 services go on when a device fails is not known*, because nobody has said what they run on, or *What is behind 7 wall sockets is not written down*. Then no point of failure is **None known**, and where services are open there is no high score, but **Not known**.

Devices that are only planned count here as if they were there, on the network and on a UPS or a strip alike. In Lifelines they do not count until they are in use, and services are counted as Lifelines does. If a part of your design is planned, Health and the documentation say so beside the numbers: *31 planned devices count here as well. Lifelines leaves them out until they are in use.*

| Score | Word |
| --- | --- |
| 80 to 100 | Sound |
| 60 to 79 | Fair |
| 40 to 59 | Fragile |
| Below 40 | Weak |

Two things matter more than the number, so NexMap says these words in place of those in the table:

- **No backup**: up to 15 connected devices, and a score below 80. Most small networks hang on a box or two, and that is fine.
- **Too early to say**: most of the devices are not connected to anything yet.

A low score is not a fault, and never red. Faults are under **Checks**, and *Nothing needs attention* and *All clear* are about those. With nothing selected, the inspector lists under **Next** what would raise the score most, with a button that does it. There is no such button at home, with one router, because a second one rarely pays there, nor for a switch with only PCs on it, because each PC has one cable. The buttons, and the names of the tasks, go by the same rule as [What helps most](#what-helps-most).

**What lowers it** lists the reasons, the worst first. **Add a backup** puts a second device beside a weak one, joined to the same neighbours. **Add all backups**, under the list, does so for every weak point at once. If you want only one thing, ask [what helps most](#what-helps-most).

**Links with no backup** counts the links whose loss alone would split the network. They do not lower the score, because most desks have one cable on purpose.

Some of the [ready-made designs](examples.md) show the range: **Three-tier application** has two of everything and scores 100, **Redundant office** 90, **Three-tier campus** with one firewall 67, and **Small office** with no backups 47.

> [!TIP]
> A low score is not always bad. A home network with one router will have single points of failure, and that is fine. The score helps to compare two designs, and to see whether a change made things better.

**Make a task** beside a risk puts it on the list of the project, and [NexMap ticks it](tasks.md#make-a-task-of-what-nexmap-finds) once it is gone.

### If one cable fails, can these still talk?

At the right of Health, choose two devices. NexMap counts the paths between them that share no link.

- **No path**: they are not connected.
- **One path**: a single failure parts them. **Show on the drawing** marks the links that would.
- **Has a backup**: there are two paths or more.

## What helps most?

You have a little money, or one free afternoon. Which one thing would do the most good?

1. Open **Health** below the drawing and choose **What helps most?** You can also type it in **Search and commands**, also as "budget" or "spend". In Lifelines it is under **More**.
2. Read the list. It has at most five lines, the best first. Each says what happens today when something fails, and what happens with the change.
3. Point at a line. On the drawing, dashes show what would be new, and what is green would keep going.
4. Choose **Add it**. That is one step, and one undo takes it back. NexMap then works out the list again, so the next best thing comes up.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/whathelps-dark.webp"><img src="images/whathelps-light.webp" alt="The list of what helps most under a drawing: a second link from ACC-2 to CORE-2 is chosen, and the drawing shows it in dashes with the devices it would keep going in green"></picture>

**Make a task** beside **Add it** keeps a line for later, on the list of the project. [NexMap ticks it](tasks.md#make-a-task-of-what-nexmap-finds) when the design does what the line promises, whichever way you got there: another cable to another switch counts as well.

On the keyboard, <kbd>Up</kbd> and <kbd>Down</kbd> go from line to line, <kbd>Enter</kbd> adds the one that is chosen, and <kbd>Esc</kbd> closes the list.

A line looks like this: *A second link from ACC-2 to CORE-2. Today ACC-2 and 3 others lose the internet if CORE-1 fails. With this, they keep it.* You can check it yourself: add it, choose **Test**, and fail CORE-1. NexMap has done just that, on a copy, before it says so. For gear in racks it does the same with [If a feed fails](rack-power.md#see-what-a-feed-failure-does). If gear in a rack has no power at all today, the power strip that turns it on comes first.

Each line says what it takes:

| Mark | Meaning |
| --- | --- |
| **Costs nothing** | A cord that is there goes in an outlet that is there |
| **Only a cable** | Both ends have a free port, and the line says which |
| **A cable** | Something else is to be seen to first: the line says whether a module or a converter goes in between, no port is free, or not every port is written down |
| **A power supply** | One more, for gear with an empty bay |
| **A power strip** | One more in the rack |
| **A device** | A second one beside a device that much hangs on |

NexMap names no prices. If you gave a device a price, the line about a second one says it.

### How the order is made

NexMap lets every device, every link, every port channel and each power feed fail, one at a time, and adds up what is lost. The change that lowers this sum most comes first. Among equals, the cheaper one does. Gear that stays on when a feed fails, but still has no way out because what it hangs on is dark, comes after all of these.

Not everything counts the same:

| What is lost | Counts |
| --- | --- |
| Servers, storage, phone systems and recorders | 4 |
| Network gear, such as switches, firewalls and Wi-Fi | 2 |
| Everything else, such as computers, printers and cameras | 1 |
| Panels, power strips and other gear that no traffic ends at | 0 |

### What it leaves out

- **What is as it should be.** A home with one router gets no list: one router is normal there, and a second one rarely pays. A computer or a printer has one cable, and that is fine too.
- **A second provider.** That is a contract and nothing to draw. NexMap says so when everything hangs on one.
- **Ways round a firewall**, links between two sites, and anything that breaks [a rule you keep](rules.md) or is on a locked layer.
- **A UPS.** It bridges a short cut in the power. When a feed is gone for good, the UPS on it goes too, so by this test it saves nothing.
- **What nobody has said.** If gear does not say how many power supplies it has, NexMap does not promise that there is a second one.

If one second device joined to everything is the step, the line says which of those have no free port. One that has two cables to the first device can give one of them to the second.

If nothing would help, it says so, names what still hangs on which device, and says why. Where no device is left that others hang on, it names the link that still has no backup, if there is one. If gear in a rack has no power even now, it says that first. When it takes a while, with thousands of devices, the first lines are there early, and it says that it is still looking.

> [!NOTE]
> A second way between two switches makes a loop. Switches that are managed cope with that, if spanning tree is on. Simple ones do not.

## Check a path

1. Open **Path** below the drawing, or select two devices, right-click and choose **Check the path between them**.
2. Choose **From** and **To**, by name or by clicking the device on the drawing. **Use selection** takes the two you selected.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/path-dark.webp"><img src="images/path-light.webp" alt="A path check between a file server and a computer, with the way marked on the drawing and what was checked listed below"></picture>

| Answer | Meaning |
| --- | --- |
| **Reachable** | There is a path, and addresses and gateways fit. |
| **Likely** | There is a path, but something could not be checked, or looks off. |
| **Blocked** | They are joined, but the design as drawn stops the traffic. |
| **No path** | Nothing connects them. |

**The way there** lists each hop with its ports. **What was checked** gives the reasons: whether both have addresses, whether they share a subnet, whether something can route between their subnets, and whether each can reach its gateway. It also warns when the VLAN changes with no router in between.

Traffic between two subnets needs something that routes. That is a router, firewall, SD-WAN edge, or cellular router, or a VPN, NAT or internet gateway. A switch counts only if its role says so, such as `L3` or `layer 3`.

> [!WARNING]
> This checks the design you drew: its links, addresses and VLANs. NexMap does not know your routing tables or firewall rules, and sends nothing over your network.

## Keep it that way

Switch on the rule **No single point of failure**, and [enforce it](rules.md#enforce-a-rule). NexMap then takes back a change that would add one.
