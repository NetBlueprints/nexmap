# Import a spreadsheet

Save your sheet as CSV, or copy the rows. The first line has to name the columns. Commas, semicolons and tabs all work. Then choose **Import**: see [Import](import.md).

<picture><source media="(prefers-color-scheme: dark)" srcset="images/importtable-dark.webp"><img src="images/importtable-light.webp" alt="A table being imported: which column holds what on the left, and the devices it would add on the right"></picture>

## Match the columns

NexMap guesses what the rows are and which column holds what. Correct it on the left:

- **Each row is one of your**: Devices, Links, Subnets or VLANs.
- **Match the columns**: choose the column for each field, or **None**. A sample from the column stands under it.

**Columns not used** lists the rest. They are not lost from your file. They are only not brought in.

## Devices

```csv
Name,Type,Vendor,Model,Role,Location,Management IP,Notes,Look
core-1,switch,Example,E9300,core,Head office,10.20.0.2,Main room,48-port
fw-1,firewall,Example,E80,edge,Head office,10.20.0.1,,
yard-1,camera,Example,V2,cctv,Yard,10.20.30.11,Faces the gate,dome
```

| Field | Columns it finds by itself |
| --- | --- |
| **Name** (needed) | name, device, hostname, host |
| **Type** | type, device type, device role, role, kind |
| **Vendor** | vendor, manufacturer, make |
| **Model** | model, model number, model no |
| **Role** | role, device role, function |
| **Location** | location, site, room, rack |
| **Management IP** | management ip, mgmt ip, ip, ip address, address, primary ip |
| **Notes** | notes, description, comment |
| **Look** | look, form, form factor, variant |
| **Status** | status, state, lifecycle. `Planned`, `Active`, `Maintenance` and `Decommissioned` are read. |
| **Serial number** | serial, serial number, serial no |
| **Asset tag** | asset tag, asset, asset number |
| **Owner** | owner, owned by |
| **Warranty ends** | warranty expiry, warranty ends, warranty |

Rows without a name are skipped. A device whose name is in your design already is added as a second one, and the checks then say that they share a name.

## Links

Import the devices first. A link goes by the names of its devices.

```csv
Source,Source port,Target,Target port,Type,Bandwidth,VLAN,Mode,Name
core-1,Gi1/0/1,fw-1,Gi0/2,copper,1G,"10,20",trunk,Uplink
```

| Field | Columns it finds by itself |
| --- | --- |
| **From device** (needed) | source, from, a, src, from device, device a |
| **From port** | source interface, source port, from port, a port, local port, port |
| **To device** (needed) | target, to, b, dst, destination, to device, device b |
| **To port** | target interface, target port, to port, b port, remote port, or a second port |
| **Link type** | type, link type, media, cable |
| **Bandwidth** | bandwidth, speed, rate |
| **VLAN** | vlan, vlans, vlan id, allowed vlans, tagged vlans |
| **Native VLAN** | native vlan, native, untagged vlan |
| **Mode** | mode, port mode, switchport mode. Only `access` and `trunk` are read. |
| **Port-channel** | lacp, lag, port channel, channel group, bundle |
| **Circuit ID** | circuit id, circuit |
| **Name** | name, link, link name |

If a name matches no device, or more than one, the row is skipped and listed under **Left out**.

## Subnets and VLANs

```csv
Subnet,Name,Gateway,VLAN,Zone,Notes
10.20.0.0/24,Office,10.20.0.1,10,Inside,Staff only
```

A heading of `range`, `cidr`, `subnet` or `prefix` tells NexMap that a table is about subnets. For any other, choose the kind and the column yourself.

| Table | Fields |
| --- | --- |
| Subnets | **Range** (needed), **Name**, **Gateway**, **VLAN**, **Zone**, **Notes** |
| VLANs | **VLAN** (needed: the number), **Name**, **Zone**, **Notes** |

```csv
VLAN ID,Name,Notes
10,Staff,
30,Cameras,No way to the internet
```

## Words for types

The **Type** column takes the name of a type, such as `Access point`, `Patch panel` or `camera`, in any case and with or without spaces. You can put the look in with it: `dome camera`. Shorthands such as `fw`, `sw`, `srv` and `nvr` work too.

Every name you see on the screen is understood, and so is every name in an export, although a few differ: a **Desktop** is a `PC` in files, an **Internet provider** is an `ISP`, and a plain **Device** is a `Node`.

A type that NexMap does not know becomes a plain device, and is listed under **Left out**. Change it later in the inspector.

> [!TIP]
> Not sure how to set out a table? Export **Devices** or **Links** from any project, and use that file as a pattern. What NexMap exports, it can read again.
