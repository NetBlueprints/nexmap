# Limits

NexMap sets limits so that a damaged or hostile file cannot fill your memory. Few people will meet them. When you do, NexMap says which limit it was.

## Designs

There is no set limit to the number of devices or links. NexMap is built to stay quick with 5,000 devices and 10,000 links. Beyond that it slows down, depending on your computer.

| What | Limit |
| --- | --- |
| Size of a project file | 128 MB. Pictures take most of it. |
| Undo | 500 steps, until you close the project |
| Zoom | Up to 800% |
| Rack height | 1 to 1,000 units |
| Power supplies of a device | 8 |
| VLAN numbers | 1 to 4094 |
| A picture in a design | 100 million pixels to open. It is kept at up to 4,096 pixels on the longest side. |
| A logo | 10 MB, 50 million pixels and 16,384 on a side to open. It is kept at up to 2,048 pixels and 512 KB. |
| All logos of a project together | 20 MB |
| Rules in a rules file | 500 |
| Number a rule may ask for | 500 |
| Overlaps listed by the checks | 1,000 of a kind |

## The library

| What | Limit |
| --- | --- |
| Versions NexMap keeps by itself | 50 for each project |
| Versions with a name | 100 for each project |
| Tasks | 10,000 for each project |
| Notes about a project | 256 KB |
| Folders inside folders that are searched for files | 16 deep |
| Files looked at in the library folder | 50,000 |
| Password | At least 8 characters |

## Importing

| What | Limit |
| --- | --- |
| Size of a file or paste | 20 MB |
| Rows and columns of a table | 50,000 and 200 |
| Devices and links from a table, scan or diagram | 20,000 and 50,000 |
| Devices from a Visio drawing | 5,000 |
| Pages of a Visio drawing, and shapes on one | 200 and 10,000 |
| Devices and links from neighbour tables | 5,000 and 20,000 |
| Devices whose own output is read in one paste | 500 |
| Hosts taken from ARP tables | 1,000 |
| Length of a name | 256 characters |
| Length of notes | 10,000 characters |

## Text, lists and tools

| What | Limit |
| --- | --- |
| NexText | 5 MB |
| Parts list | 2,000 lines, 1 MB, and 100 of one item |
| Parts in one split of a subnet | 1,024 |
| Cables followed through panels | 32 ports in a run |

## Exporting

| What | Limit |
| --- | --- |
| A PNG or JPG | 16,384 pixels on a side, and 80 million in all. A larger one is made smaller, and NexMap says so. |

For a very large drawing, choose SVG, which has no such limit, or a [PDF over several sheets](export.md#pdf).

## What NexMap does not do

It is as well to know this before you begin:

- **It is not a monitor.** It does not know whether a device is up.
- **It does not find your network by itself.** Import a [scan](import.md#nmap) or [what your switches print](import-from-devices.md).
- **It does not set anything up.** The [configurations](device-configs.md) are a beginning for you to finish.
- **It does not simulate routing or firewall rules.** Path checks go by links, addresses and VLANs.
- **Two people cannot edit one design at the same time.**
- **Checks for IPv6** cover addresses, but not yet overlaps and gateways of ranges.
- **It speaks English only**, for now.
