# Type in what there is

The quickest way to write down a whole network: a list with a line for each thing. NexMap shows beside it what it understood, and adds nothing before you say so. It is made for the [sheet](sheet.md), and works for the diagram just as well.

1. In [Lifelines](services.md), press **Type in** above the sheet, or run **Type in what there is** from **Search and commands**.
2. Type. <kbd>Enter</kbd> begins the next line as far in as the last. <kbd>Tab</kbd> moves it in, and <kbd>Shift</kbd>+<kbd>Tab</kbd> out again. To leave the field with the keyboard, press <kbd>Esc</kbd> and then <kbd>Tab</kbd>, or <kbd>Ctrl</kbd>+<kbd>Tab</kbd>.
3. Press <kbd>Ctrl</kbd>+<kbd>Enter</kbd>, or **Add**. On a Mac it is <kbd>Cmd</kbd>+<kbd>Enter</kbd>.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/typing-dark.webp"><img src="images/typing-light.webp" alt="A small lab as a list at the left: networks, a firewall, a switch and what hangs on it. At the right, what each line came to be, and one line that needs a word more"></picture>

Never done it? **Try the example** puts a small network into the field, for you to change. **Begin with what is there** writes your design as such a list.

Close the window at any time. What you typed is there when you come back, until you close NexMap. It is in no file before you add it. Lines that look like passwords are named above the result and left out, unless you tick them: see [Passwords in a design](privacy.md#passwords-in-a-design). A [Compose file](services.md#read-a-docker-compose-file) and a [table of services](import-services.md) open in their own windows.

It is one step for **Undo**. If something is in the design already, a line with its name adds to it, and is no second one. So you can type the names first and the rest another day.

If a line names again what a service needs, in another way, it changes that need. The right side says "Was: DNS. Now: DNS or DC02", and **Add instead** keeps both.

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
- **Further in** means that it hangs on the line above. Under a switch it is plugged in, under a server it runs there, and under a UPS it takes its power from it and has no cable to it.
- `A > B > C` joins each to the next.
- `#` begins a remark.
- **`wifi: access point` is a thing called wifi.** Words such as `wifi`, `dns`, `gateway` and `storage` are said of the line above only with a value of their kind: `gateway: 10.0.20.1`, `storage: 4x 4 TB`. NexMap says which it took. Under an access point or a router, `wifi: Home, Home guests` gives the names of its Wi-Fi networks.

Every line that you type is on the right side: as a thing, in what is said of the thing above it, or as one that is not added.

| Of | You can say |
| --- | --- |
| A network | `HOME 20 10.0.20.0/24`, or `HOME vlan 20`. Then `reaches SERVERS, internet`, or `reaches nothing`. `reaches THINGS (Home Assistant)` means only that. |
| A device | What it is: `switch`, `server`, `NAS`, `access point`. Its address, its name in the network, its system. |
| What is inside it | `16 GB`, `14 cores`, `2x 2 TB NVMe`, `RAID 5 33 TB` |
| Its ports | `8x 2.5G`, `2x SFP+ 10G`, `24 ports` |
| Its cable | `10G`, `vlan 20`, `trunk`, `PoE`, `port 3`, or `over Wi-Fi`. Without a port, it takes the next free one. |
| Its Wi-Fi | `Wi-Fi Guests VISITORS`, the name and the network |
| The line from outside | `1G/500M`, down and up |
| A service | What it is, if its name does not say so. `needs pictures`, `443/tcp`, its address and its name for people. |
| From where it is reached | `open`, `open through Caddy`, or `inside` |

A word that NexMap does not know is said beside its line and kept, mostly as a note. If it looks like a slip, such as `swich`, NexMap asks whether you meant `switch`. It guesses nothing. A service from the [catalogue](services.md#add-a-service) gets only the ports and needs that you type.

## Paste what you have

A list from a note or a chat, or rows from a table, can be pasted as they are. Bullets, numbers, ticks, tabs, semicolons and capitals do no harm. A table may have a row of titles, such as `Name`, `IP`, `Type` and `VLAN`. NexMap reads its own kind of list and no other format, so look at the right side before you press **Add**.

Notes of your own are read as well, as far as they are plain:

| In a note | What it is |
| --- | --- |
| `Office computer`, `Router from the phone company` | A computer, a router. The word for it may be in the name. |
| `server "dock"  ryzen 5600, 64gb` | A server called dock, with what is inside it |
| `fw = OPNsense on a little box, 192.0.2.1` | A firewall called fw |
| `p3 nas` under a switch | The NAS there is, in port 3 |
| `UPS apc 700 : dock, fw` | A UPS that feeds the two |
| `nfs shares media + backups` | Two shares of that machine |
| `todo - renew the certificate` | Something to do, which is not added |

A phone is on Wi-Fi, and so is what stands under an access point.

## Take it out again

**Typed list** in the [export](export.md) is your design as a text file, with the same words. Change it and type it in again: what is there stays, and what you wrote is added. A line that you take out removes nothing. What the list has no words for, such as racks and places, is not in it. Its last line says how many details are left out.

A few words help where a plain one would be read as something else:

| Write | For |
| --- | --- |
| `"Shop, upstairs": switch` | A name with a comma, a colon or `>` in it |
| `service` | Something that runs, under a device where it would be plugged in |
| `online` | Something that runs on the internet |
| `role`, `maker`, `model`, `system`, `note` | What follows is just that, as in `role media box` |
| `also on core-2` | Joined to a second device as well |
| `needs dns-1 or dns-2` | Either of the two will do |
| `needs 2 of a, b, c` | Any two of the three will do |
| `works better with cache` | It runs without, with less |
| `needs Postgres on den` | The one on den, where several have that name |
| `device` | A thing of its own, under a server where it would run on it |
| `2nd of this name` | Another thing of the same name, and not the first one again |
| `runs nowhere yet` | A service that nobody has placed, where others have its name |

For the devices alone, and to change or remove them as text, there is [NexText](nextext.md).
