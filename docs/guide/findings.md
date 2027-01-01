# Every finding explained

This page lists what [Checks](checking-your-design.md) and Health can say, what it means and what to do. In the messages, NexMap fills in the names from your design.

Any of these can become [a task that NexMap ticks](tasks.md#make-a-task-of-what-nexmap-finds) once it is put right. Choose **Make a task** beside it.

## Addresses

### An address is used twice

*10.10.10.21 is used in 2 places.* Error. Two devices or ports have the same address, so only one would get the traffic. Change one, or choose **Resolve**.

### An address is not valid

*"10.0.0.300" on FW-1 is not a valid IP address.* Error. Each part of an IPv4 address goes from 0 to 255. If there is a `/`, the number after it goes up to 32, or 128 for IPv6.

### An address is in none of your subnets

*192.0.2.40 on File store is not in any of your subnets.* Warning. Either the address or the IP plan is wrong. Correct the address, add the range, or choose **Add subnet**. You see this only once the design has subnets.

## Subnets

### A range is not valid

*"10.0.0.0/33" is not a valid range.* Error. Write it like `10.0.0.0/24`.

### Subnets overlap

*Subnets 10.0.0.0/16 and 10.0.1.0/24 overlap.* Warning. Some addresses belong to both. That can be on purpose, if one is a summary of others. Otherwise make one smaller, or move it. The [subnet calculator](addressing.md#the-subnet-calculator) helps to split a range.

### A subnet has no gateway

*Subnet 10.0.0.0/24 has no gateway.* Warning. Its devices have no way to other networks. Type one in the IP plan, or choose **Set gateway**. If the subnet is closed off on purpose, leave the warning.

### A gateway is not an address

*Gateway "router" of 10.0.0.0/24 is not an IPv4 address.* Error. Type the router's address, not its name.

### A gateway cannot work

*Gateway 10.0.1.1 is outside 10.0.0.0/24.* Or: *is the network address*, or *the broadcast address*. Warning. A gateway has to be one of the addresses a device can have in that range. The message says which those are.

### An IPv6 range is not checked

*2001:db8:1::/64 is an IPv6 range. Its overlaps and gateway are not checked yet.* Note. Nothing is wrong. Check these two things yourself.

## VLANs

### A VLAN is defined twice

*VLAN 10 is defined 2 times.* Error. The list of VLANs has the number twice. Remove one, or choose **Renumber copies**.

### A VLAN number is out of range

*VLAN 5000 is out of range.* Error. Numbers go from 1 to 4094.

### A trunk carries no VLANs

*The link from SW-1 to SW-2 is a trunk but does not say which VLANs it carries.* Warning. List them, so that the checks and the starter configurations know.

### An access link carries several VLANs

*...is an access link but carries 3 VLANs. It should carry one.* Warning. Take the others off, or choose **Make it a trunk**.

### A port channel disagrees with itself

*The links in port-channel Po1 disagree on which VLANs they carry*, or *on access or trunk mode*. Warning, in Health. Links that are bundled must be set up alike, or the bundle does not come up. Select them all and change them together. Each one lowers the soundness score by 5.

## Devices and links

### A device has no name

*A device has no name (Printer).* Warning. Type one, or choose **Name it**.

### Devices share a name

*2 devices are called "SW-1".* Warning. Exports and imports go by name, so give each its own, or choose **Rename copies**. Capitals make no difference.

### A device has no links

*Printer has no links.* Note. Join it, unless you are still drawing. Panels, power strips and other gear that is only in the rack needs none, and is not reported. If this device is only in the rack, say so under [Belongs](devices.md#network-rack-or-both).

### A link has a loose end

*Link "Uplink" is not connected to a device at its second end.* Error. This comes from files made elsewhere. Choose **Remove link**, and draw it again if you need it.

### Services use folders on a machine that is not here

*5 services use folders on 192.0.2.20, which is not in this design. What stops without it is more than NexMap can say.* Warning. A [Compose file](services.md#read-a-docker-compose-file) said where their folders are. Add the device with that address, and the services are joined to it by themselves. Until then every answer about what stops begins with "At least".

### A link uses a port that is gone

*A link uses a port that was removed from SW-1.* Warning. Choose another port for the link, or **Unassign port**.

### Two ports do not fit

*The link from SW-1 to SRV-1 joins ports that do not fit. PSU-A is a power inlet. It takes a power cord, not a network cable.* Warning. The message says what would work. For a link, **Unassign ports** keeps the link and lets go of its ports, so that you can choose others. For a cable in a rack, **Remove the cable** takes it out. [What fits what](rack-cabling.md#what-fits-what) has the whole list.

NexMap does not let you make such a cable. One can come from an older file or an import, and stays until you decide.

### Something belongs in between

*The link from SW-1 to SRV-1 needs something in between. Te1/1/1 is an SFP+ port and eth0 is an RJ45 port.* Note. Choose the link, and under **Needs something in between** pick a module, a converter or another port. The button on the finding puts in the best one. If you know that it is right, choose **Connect as it is**. See [Something in between](rack-cabling.md#something-in-between).

### Several links use one port

*2 links use the port SW-1 Gi1/0/1.* Warning. A port takes one cable. Choose another port for one of them. For a radio, or a port that stands for many, leave the warning.

## Racks

### Gear overlaps in a rack

*SW-1 and SW-2 overlap in Core at U20.* Error. Move one in the [rack designer](rack-designer.md).

### Gear is outside its rack

*UPS takes U41 to U44, but Core has U1 to U42.* Warning. Move it down, or make the rack higher.

### Gear is too deep

*SRV-1 is 758 mm deep, but Wall rack fits 400 mm.* Or two devices are back to back, and need more room than there is. Warning. Move the gear to a deeper rack, or correct the depth.

### A patch panel has too many ports

*Panel A has 96 ports in 1U. That many need at least 2U.* Warning. NexMap counts 48 ports to a unit. Make the panel taller or split it.

### A panel port is wired wrongly

*Panel A 13 is wired through to a port that is not wired back to it.* Or *to itself*, *to a port on another device*, or *to a port that no longer exists*. Error. Front and rear ports of a panel come in pairs. Open the port in the inspector and choose under **Wired through to**.

### Cabled in the rack, not drawn

*Phone 1 and 7 more devices have a cable, but no link on the diagram.* Note. **Add rack gear to the diagram** draws them all. If one is only meant to be in the rack, set that under [Belongs](devices.md#network-rack-or-both). To look at each, see [Compare the diagram with the cabling](rack-checks.md#compare-the-diagram-with-the-cabling).

## Places

### Places are inside each other

*These locations are inside each other: HQ, Floor 1.* Error. Move one of them out to break the ring.

### A place no longer exists

*Rack Core is in a location that no longer exists.* Or a place is inside one that is gone, and shows at the top. Warning. Choose another place.

### Places share a name

*2 locations in the same place are called "28", so their paths look the same.* Warning. Rename one, or change its short code.

### Places are in an unusual order

*Floor 1 (floor) is inside Room 4 (room), which is an unusual order.* Note. The usual order is site, building, floor, room, row.

## Resilience

These are in **Health**. [The soundness score](health-and-tests.md#the-soundness-score) shows how they count.

### A single point of failure

*SW-1 is a single point of failure. Losing it cuts off 5 devices.* Warning. Those devices have no other way out. If the racks have cables that the diagram lacks, it adds *as drawn on the diagram*. Add a second path, or choose **Add a backup**. For a small network it may be a risk you accept.

### The network is in pieces

*The network is in 2 separate pieces with no path between them.* Note. Join them, or leave it if they are meant to be apart.

### Links were guessed from a scan

*Some links were guessed from a scan, not confirmed by cabling.* Note. They came with an import. Read results about failures with care until you have checked the links.

## More than can be listed

*There are more overlapping subnets than are listed here.* Note. NexMap stops after 1,000 overlaps of a kind. Put some right to see the rest.
