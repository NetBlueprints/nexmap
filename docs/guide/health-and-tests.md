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

- **Any exit** is any way out of the network. That is the internet if you drew it, or else a carrier's cloud, or else your routers and firewalls. If you drew none of these, what counts is staying joined to the larger part of the network.
- A device: whatever can still reach that one, such as a server.

**Restore all** brings everything back.

## The soundness score

Open **Health** below the drawing. **Topology soundness** is a number from 0 to 100. The inspector shows it too.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/health-dark.webp"><img src="images/health-light.webp" alt="The Health panel: the soundness score, what lowers it, and a question about two devices"></picture>

The score starts at 100. A device that cuts off all others when it fails takes 25, and one that cuts off half of them takes half that. A port channel that disagrees takes 5, and separate pieces take 10.

So your only firewall costs far more than a switch with two desks on it.

A **single point of failure** is a device whose loss cuts others off from every way out, as the stress test measures it. The rule **No single point of failure**, the marks on an export and **Add a backup** go by the same list. Your provider and other clouds are not on it, because they are outside your design: a second provider is a decision, not a drawing. The stress test shows what happens without one.

| Score | Word |
| --- | --- |
| 80 to 100 | Sound |
| 60 to 79 | Fair |
| 40 to 59 | Fragile |
| Below 40 | Weak |

Two things matter more than the number, so NexMap says these words in place of those in the table:

- **No backup**: up to 15 connected devices, and a score below 80. Most small networks hang on a box or two, and that is fine.
- **Too early to say**: most of the devices are not connected to anything yet.

A low score is not a fault, and never red. Faults are under **Checks**, and *Nothing needs attention* and *All clear* are about those. With nothing selected, the inspector lists under **Next** what would raise the score most, with a button that does it.

**What lowers it** lists the reasons, the worst first. **Add a backup** puts a second device beside a weak one, joined to the same neighbours. **Add all backups** does so for every weak point at once.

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
