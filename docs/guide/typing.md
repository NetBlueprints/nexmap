# Type in what there is

The quickest way to write down a whole network: a list with a line for each thing. NexMap shows beside it what it understood, and adds nothing before you say so. It is made for the [sheet](sheet.md), and works for the diagram just as well.

1. In [Lifelines](services.md), press **Type in** above the sheet, or run **Type in what there is** from **Search and commands**.
2. Type. <kbd>Enter</kbd> begins the next line as far in as the last. <kbd>Tab</kbd> moves it in, and <kbd>Shift</kbd>+<kbd>Tab</kbd> out again.
3. Press <kbd>Ctrl</kbd>+<kbd>Enter</kbd>, or **Add**. On a Mac it is <kbd>Cmd</kbd>+<kbd>Enter</kbd>.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/typing-dark.webp"><img src="images/typing-light.webp" alt="A small lab as a list at the left: networks, a firewall, a switch and what hangs on it. At the right, what each line came to be, and one line that needs a word more"></picture>

It is one step for **Undo**. If something is in the design already, a line with its name adds to it, and is no second one. So you can type the names first and the rest another day.

## An example

```
HOME 20 10.0.20.0/24: reaches SERVERS, internet
SERVERS 30 10.0.30.0/24: reaches internet

Internet > gate > core
gate 10.0.10.1: firewall, OPNsense 26.7, 1G/500M
core: switch, 8x 2.5G, 2x SFP+ 10G
  den 10.0.20.15: workstation, vlan 20, 32 GB
  hall: access point, PoE, Wi-Fi Home HOME
  ridge 10.0.10.20: server, Proxmox, port SFP+1, 10G
    Caddy 10.0.30.2: open, 443/tcp
    Immich 10.0.30.14: needs pictures, open through Caddy
  cellar 10.0.30.5: NAS, 4x 12 TB disks, RAID 5 33 TB
    pictures: NFS
UPS
  ridge
  cellar
```

## How a line is read

- **The name comes first.** An address may stand right after it.
- **After a colon** is whatever is known, with commas between.
- **Further in** means that it hangs on the line above. Under a switch it is plugged in, under a server it runs there, and under a UPS it takes its power from it.
- `A > B > C` joins each to the next.
- `#` begins a remark.

| Of | You can say |
| --- | --- |
| A network | `HOME 20 10.0.20.0/24`, or `HOME vlan 20`. Then `reaches SERVERS, internet`, or `reaches nothing`. `reaches THINGS (Home Assistant)` means only that. |
| A device | What it is: `switch`, `server`, `NAS`, `access point`. Its address, its name in the network, its system. |
| What is inside it | `16 GB`, `14 cores`, `2x 2 TB NVMe`, `RAID 5 33 TB` |
| Its ports | `8x 2.5G`, `2x SFP+ 10G`, `24 ports` |
| Its cable | `10G`, `vlan 20`, `trunk`, `PoE`, `port 3`. Without a port, it takes the next free one. |
| Its Wi-Fi | `Wi-Fi Guests VISITORS`, the name and the network |
| The line from outside | `1G/500M`, down and up |
| A service | What it is, if its name does not say so. `needs pictures`, `443/tcp`, its address and its name for people. |
| From where it is reached | `open`, `open through Caddy`, or `inside` |

A line that NexMap does not understand is told, and what it says goes to the notes. It guesses nothing. A service from the [catalogue](services.md#add-a-service) gets only the ports and needs that you type.

For the devices alone, and to change or remove them as text, there is [NexText](nextext.md).
