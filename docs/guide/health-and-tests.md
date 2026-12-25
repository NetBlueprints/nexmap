# Failures and paths

What happens if this switch dies? Can the camera reach the recorder? NexMap answers from what you drew.

## Stress test

1. Choose **Test** over the drawing. The command is **Stress test**.
2. Click a device to fail it. Everything that loses its way out goes red, spreading from where it began.
3. Click more devices to fail them too. Click one again to bring it back.
4. Choose **Done**, or press <kbd>Esc</kbd>.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/stress-dark.webp"><img src="images/stress-light.webp" alt="One switch has failed. Eight devices are cut off, and the bar below says so in words"></picture>

Nothing in the design changes. The bar says what the failure does, such as *8 devices isolated: no path to the network*. If traffic takes another way instead, it says how many backup links are in use, and the drawing shows the detour.

**Reach to** decides what counts as connected:

- **Any exit** is any way out of the network. That is the internet if you drew it, or else your router or firewall.
- A device: whatever can still reach that one, such as a server.

**Restore all** brings everything back.

## The soundness score

Open **Health** below the drawing. **Topology soundness** is a number from 0 to 100. The inspector shows it too.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/health-dark.webp"><img src="images/health-light.webp" alt="The Health panel: the soundness score, what lowers it, and a question about two devices"></picture>

It starts at 100. NexMap takes off:

| For | Points |
| --- | --- |
| Each single point of failure: a device whose loss splits the network | 8 |
| Each port channel whose links disagree | 5 |
| A network that is in separate pieces | 10 |

| Score | Word |
| --- | --- |
| 80 to 100 | Sound |
| 60 to 79 | Fair |
| 40 to 59 | Fragile |
| Below 40 | Weak |

**What lowers it** lists the reasons. **Add a backup** puts a second device beside a weak one, joined to the same neighbours. **Add all backups** does so for every weak point at once. NexMap leaves out what is outside your design, such as your provider: a second provider is a decision, not a drawing.

**Links with no backup** counts the links whose loss alone would split the network. They do not lower the score, because most desks have one cable on purpose.

> [!NOTE]
> The score counts every device whose loss leaves anything on its own, also a provider beyond your firewall. The rule **No single point of failure** and **Add all backups** go by who loses the way out. So with two providers, each behind its own firewall, Health names both firewalls, although the rule is kept.

> [!TIP]
> A low score is not always bad. A home network with one router will have single points of failure, and that is fine. The score helps to compare two designs, and to see whether a change made things better.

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
