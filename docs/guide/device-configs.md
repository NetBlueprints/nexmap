# Starter configurations

NexMap can write the beginning of a configuration for your switches, routers, firewalls and servers: names, VLANs, ports and addresses, as your design records them.

> [!WARNING]
> This is a starting point, not a finished configuration. Read every line before you use it, and try it away from your live network.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/configs-dark.webp"><img src="images/configs-light.webp" alt="A starter configuration for a switch, with its VLANs and trunk ports, and a list of devices beside it"></picture>

## Make one

1. Select a device and choose **Starter config** in the inspector. The command is **Starter configuration**. In **Export**, it is **Device configs**.
2. Check the **Syntax**. NexMap picks it from the vendor and model.
3. Look through **To do**.
4. Choose **Copy** or **Save...** for one device, or **Save all...** for a ZIP with all of them.

Changing the design changes the configuration. There is nothing to keep in step by hand.

## Which syntaxes

| Syntax | Chosen for |
| --- | --- |
| Cisco IOS / IOS-XE | Cisco switches and routers |
| Arista EOS | Arista |
| Juniper Junos (set) | Juniper, as `set` commands |
| Aruba AOS-CX | Aruba and HPE switches of the CX kind |
| MikroTik RouterOS | MikroTik |
| Linux netplan | Servers and virtual machines |

If no vendor is set, Cisco IOS is a guess, and NexMap says so. For a vendor it has no syntax for, it shows an example only. That holds also for Cisco NX-OS, IOS-XR, Meraki, firewalls and Small Business switches, and for Windows and VMware servers. **Save all** leaves those out until you pick a syntax yourself.

## What is in it

- The host name.
- VLANs with their names.
- Ports: a description that says what is at the other end, access or trunk, which VLANs, the native VLAN, and addresses.
- Interfaces of VLANs that have an address.
- The management address, where the diagram says which port or VLAN holds it.
- A default gateway, for devices that do not route.

## What is not

Logins, SNMP, access rules, spanning tree and routing protocols. NexMap knows nothing about these, so it does not pretend to.

What the design leaves open becomes a line with `TODO`, and stands under **To do**. Common ones are:

| To do | What to add to the design |
| --- | --- |
| no management IP is set | A [management address](devices.md#describe-a-device) |
| the diagram does not say which VLAN or port holds it | Put the address on the port, or give its subnet a VLAN |
| the link to SW-2 has no port on this device | Choose the port under **Ends** on the link |
| the link lists several VLANs but is not marked as a trunk | Set its **Mode** |
| no default route: the diagram does not record the next hop | Write the route yourself |
| the link belongs to port-channel "Po1", which is not set up here | Set up the bundle yourself |

## Text from your design

Names and notes go into a configuration only as letters, digits and a few harmless marks. A name cannot smuggle in a command. Accents are dropped, so *Zürich* becomes *Zurich*, and a name may come out shorter than you wrote it.

## The better the design, the better the result

Before you make configurations, put right what [Checks](checking-your-design.md) finds. Then give each link its ports, VLANs and mode. If your switches run already, [import what they print](import-from-devices.md) first.
