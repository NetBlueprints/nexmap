# Import from switches and routers

Paste what a switch prints, and NexMap works out neighbours, links, ports, VLANs, addresses, models and serial numbers. It does not log in to anything. You run the commands, and copy what they print.

## Do it

1. Log in to a switch and run one or more of the commands below.
2. Copy everything, with the line you typed. The prompt, such as `core-1#`, tells NexMap which device is speaking.
3. In NexMap, choose **Import**, then **Paste what you copied**. You can also paste straight on the drawing.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/importoutput-dark.webp"><img src="images/importoutput-light.webp" alt="Output of a switch being imported: which device is which on the left, and every new or conflicting value on the right"></picture>

You can paste several commands, and several devices, in one go. A saved session in a `.txt` or `.log` file works as well.

## Which commands

| For | Command |
| --- | --- |
| Neighbours and links, with models and addresses | `show cdp neighbors detail` |
| The same, from other makers | `show lldp neighbors detail` |
| Only names and ports | `show cdp neighbors`, `show lldp neighbors` |
| Ports, VLANs, speeds, connectors and modules | `show interfaces status` |
| VLAN names | `show vlan brief` |
| Addresses of ports | `show ip interface brief` |
| Models, serial numbers and the modules in ports | `show inventory`, `show version` |
| Which VLAN a port learned addresses in | `show mac address-table` |
| Hosts and their addresses | `show ip arp`, or `arp -a` on a computer |
| All of it | `show running-config` |

The layouts it knows best are those of Cisco IOS, IOS-XE and NX-OS, and Arista EOS. From a configuration it takes the host name, VLANs, and the description, address, speed, mode and VLANs of each port, with the voice VLAN and those a trunk allows. A trunk that names none carries all of them, and NexMap leaves its VLANs open. That a port is a trunk is kept with its link. If there is no link at that port yet, NexMap says so: bring in the neighbours, then paste the configuration again.

> [!TIP]
> Turn off paging first, such as with `terminal length 0`. Otherwise the output has gaps. Left-over `--More--` marks do no harm.

A short example that you can try:

```text
core-1#show vlan brief

VLAN Name                             Status    Ports
---- -------------------------------- --------- -------------------------------
10   Staff                            active    Gi1/0/1, Gi1/0/2
30   Cameras                          active    Gi1/0/20
```

If a pair of ports takes [something in between](rack-cabling.md#something-in-between) and the output does not say what is there, NexMap asks before it imports.

## Which device is which

On the left, NexMap lists every device it found, and the one in your design it takes it for. It goes by name, then serial number, then address, and says which. If it is not sure, it asks. You can choose:

- a device in your design, also with **Find another device...**
- **A new device**
- **Leave out**, with its links.

If the output has no name in it, NexMap takes the device you had selected.

## The order of the ports

NexMap puts the ports of a device in the order of their numbers, whatever the output names first: `Gi1/0/1`, `Gi1/0/2` and so on, then the uplinks, then the next unit of a stack.

A device you imported with an older version may have them in another order, and so in the wrong holes of its picture. Paste its output again. If it differs, the list has **Order of the ports**. With cables on the device it is not ticked. Tick it, and every cable and link stays in the port it has. Only the picture changes, and how long a cable has to be. NexMap estimates the [lengths](rack-cabling.md#lengths) anew. It names cables whose estimates change and cables with lengths you typed that may need checking. If there are too many to name, it says how many more. Lengths you typed stay.

## Conflicts

If your design says something else, that is a **Conflict**. It is not ticked. Tick it to believe the switch. If two commands disagree with each other, NexMap uses the one closer to the live state, and says so.

## Passwords and keys

NexMap reads a configuration line by line and takes only what is listed above. Lines that set passwords, keys and communities are not among it. Somebody may have written a password into a description or the name of a VLAN. What NexMap recognises there is left out and named, and you can tick it to keep it. It cannot recognise every one, so look the descriptions over: see [Passwords in a design](privacy.md#passwords-in-a-design).

## What to expect

- CDP and LLDP only know neighbours that speak them. A computer or a camera often does not.
- ARP tables are noisy, so NexMap takes at most 1,000 hosts from them.
- Links from neighbours are what the switches said at that moment. Check them against the cabling.

[Limits](limits.md#importing) has the numbers for large networks.
