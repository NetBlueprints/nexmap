# Addresses and subnets

Write down the ranges your network uses. NexMap then hands out free addresses, shows how full each range is and finds clashes. The checks work on what you drew. NexMap never contacts your network.

[<picture><source media="(prefers-color-scheme: dark)" srcset="images/film-names-and-addresses-dark.webp"><img src="images/film-names-and-addresses-light.webp" alt="Film, no sound: a drawing is tidied, gets a range of addresses, and every device gets one of them"></picture>](https://nexmap.xyz/docs/desktop/addressing/#film-names-and-addresses)

## Add a subnet

1. Open **IP plan** below the drawing.
2. Choose **Add a subnet**. If you have [VLANs](vlans.md), it comes for the first one without a subnet, in the way the others are numbered: where VLAN 10 is `10.20.10.0/24`, VLAN 40 gets `10.20.40.0/24`. Change what does not fit.
3. Type its **Range**, such as `10.20.10.0/24`. A name, gateway, VLAN and notes are optional.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/ipplan-dark.webp"><img src="images/ipplan-light.webp" alt="The IP plan: each subnet with its range, name, gateway, VLAN and a bar that shows how much of it is in use"></picture>

**In use** counts the addresses on devices and ports. An address counts in the smallest range that holds it. The cross at the end of a row removes the subnet. Devices keep their addresses.

A network without a VLAN, such as that of a VPN, says under **May reach** what its devices get to, as in `SERVERS, internet` or `nothing`. One with a VLAN says it under [VLANs](vlans.md). If you know only its name, leave the range empty.

## Hand out addresses

| Command | What it does |
| --- | --- |
| **Suggest**, in the inspector | Gives one device the next free address. Without subnets, it goes by an address that has a prefix, such as `192.168.10.1/24` on your firewall. |
| **Suggest an address**, on a port | The same for a port. |
| **Assign addresses** | Gives one to every device that can have one and has none. With devices selected, only to those. |
| **Address the ports** | Gives one to every port without one, from the subnet its device is in. |
| **Segment into a subnet** | Puts the selected devices that have no address in a new subnet of their own: the next free /24 in 10.0.0.0/8. |

NexMap never changes an address that is set. If a device's switch port is on a VLAN with subnets of its own, the address comes from those, because no other would work there. **Assign addresses** makes a subnet that is large enough if the design has none.

Providers, clouds, patch panels, racks, UPS units and a few others take no address, and are passed over.

## Write an address

- An address may stand alone, `10.20.10.5`, or with its prefix, `10.20.10.5/24`.
- A range is written with its size, `10.20.10.0/24`. The number says how large it is: /24 holds 254 devices, and /30 holds two.
- IPv6 works for addresses and ranges. NexMap does not yet check overlaps and gateways of IPv6 ranges.

## The subnet calculator

Choose **Subnet calculator** in the IP plan. It has three parts.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/calculator-dark.webp"><img src="images/calculator-light.webp" alt="The subnet calculator fitting four networks of different sizes into one range"></picture>

**Calculate** shows what a range holds: the network, its first and last address, how many devices fit, the mask, the wildcard mask and the broadcast address.

**Split** cuts a range into equal parts, up to 1,024 at a time.

**Plan** fits networks of different sizes into a range, without waste. Write one on each line, with how many devices it needs:

```
Staff 120
Voice 60
Guests 200
Cameras 24
```

The largest goes first, each in the lowest place that is free. It says what is left over, and which networks do not fit. **Add to the IP plan** writes the ranges into your design. Ranges that are there already are left alone.

**IP plan**, with an arrow, takes you back.

## Gateways

The gateway is the address that devices send traffic to when it leaves the subnet. It is usually your router. Give every subnet one, inside its own range. The [path check](health-and-tests.md#check-a-path) needs it to say whether two subnets can talk.

If a subnet has no gateway, [Checks](checking-your-design.md) offers **Set gateway**. It takes the address of the only router, firewall or layer 3 switch in the range. If there is not exactly one, it takes the first free address.

On a line to your provider the gateway is the provider's end, not your own firewall. **Set gateway** takes the address you gave the provider's device. In a range with room for two, such as a `/30`, it takes the one that is not yours. Otherwise only your provider can say, so there is no button: type the address in the IP plan.

> [!TIP]
> A switch counts as a router only if its **Role** says so, such as `core L3 switch`. NexMap does not guess.

## Two devices with one address

That is an error, and the checks show it. **Resolve** gives new addresses to all but one: a router or firewall keeps a gateway's address, and otherwise the first device does. See [An address is used twice](findings.md#an-address-is-used-twice).
