# Connect devices

A link is a connection between two devices: a cable, fibre or radio. On a Mac, press <kbd>Cmd</kbd> where this page says <kbd>Ctrl</kbd>.

## Draw a link

1. Press <kbd>C</kbd>, or choose **Connect** over the drawing.
2. Drag from one device to another. Near enough is good enough: the link catches on the nearest device.
3. Draw more, or press <kbd>Esc</kbd> to go back to selecting.

Two devices can have several links. NexMap draws them side by side.

## Join many at once

Select the devices, right-click, and choose:

- **Join into one network**. NexMap adds the fewest and shortest links that make them all one network.
- **Join to the hub**. Each is joined to the one switch, router, firewall, load balancer or wireless controller among them.

**Connect to the internet** finds your one firewall, or your one router if there is no firewall, and joins it to the internet. It adds an internet provider if you have none. If it could be more than one device, select the right one first.

## Describe a link

Click a link to select it. The inspector shows its details.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/link-dark.webp"><img src="images/link-light.webp" alt="A trunk between two switches is selected. Each of its four VLANs is drawn as a line of its own, and the inspector shows its ends, line, colour and VLANs"></picture>

| Section | Field | What it is for |
| --- | --- | --- |
| Identity | **Label** | Its own name. Without one, the drawing shows its speed and VLANs. |
| | **Type**, **Speed** | Such as fibre and 10G. |
| Ends | **Start**, **End** | The port it uses at each end. Ports that the cable would [not fit](rack-cabling.md#what-fits-what) say so, and cannot be chosen. One that another line or a cable has already says **in use**. You can still choose it, and NexMap says what has it. At a port of a patch panel, a line below says where the cable goes on to, such as "On to sw-1 Gi1/0/5". |
| Line | | See the next part. |
| VLANs | | Switch VLANs on and off, or type them: see [VLANs](vlans.md). |
| Details | **Native VLAN** | The VLAN that a trunk carries without a number. |
| | **Port channel** | The same name on several links between two devices bundles them. |
| | **Circuit** | The provider's number for the line. |
| | **Speed down**, **Speed up** | Of a line from outside, if they differ. |
| | **Power over the cable** | It feeds what is at its end, which stops with the switch. |

## Ports that need something in between

If the two ports of a link do not go together by themselves, such as an SFP+ port and an RJ45 port, the inspector says **Needs something in between** and offers what could go there: a module, a converter, another cable or another port. Choose one, and NexMap puts it in. A module goes into the port, and a converter stands between the two devices with a link to each. **Connect as it is** leaves the link, and the checks go on naming it. [Something in between](rack-cabling.md#something-in-between) has the whole list.

## Change how a link is drawn

| Choice | Values |
| --- | --- |
| **Route** | Straight, Right-angled, Curved |
| **Line** | Solid, Dashed |
| **Arrows** | None, At the end, Both ways |
| **Thickness** | Thin, Normal, Thick, Very thick |
| **Colour** | The usual one, or one of eight |
| **Label position** | Wherever it is clear, Near the start, In the middle, Near the end |

Right-click a link and choose **Give every link this look** to make all the others match. [Settings](settings.md#canvas) decide how new links look.

## Bend a link

Select the link, take hold of it anywhere and drag. That adds a bend. Drag the round handle to move it. Double-click the handle to take it away. Changing the route takes all the bends out.

## Keep links clear of devices

If links run behind devices, right-click an empty place and choose **Route links round devices**. NexMap bends each link the shortest way that is clear, and says how many it moved. If a link cannot get round, move the devices apart. With links or devices selected, it looks only at those.

## Delete a link

Select it and press <kbd>Delete</kbd>. Deleting a device deletes its links too.
