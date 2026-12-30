# Import

Bring in what you have already: spreadsheets, drawings, scans, what your switches print, and pictures to draw over. On a Mac, press <kbd>Cmd</kbd> where this page says <kbd>Ctrl</kbd>.

## How it works

1. Open the project to import into. For a new one, start with **Blank**.
2. Choose **Import** (<kbd>Ctrl</kbd>+<kbd>I</kbd>).
3. Drop files in the window, choose **Choose a file**, or copy some text and choose **Paste what you copied**.
4. Look at what would be added and changed. Untick what you do not want.
5. Choose **Import**.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/import-dark.webp"><img src="images/import-light.webp" alt="The import window: a place to drop files, a list of what it reads, and commands to ask a switch"></picture>

Nothing in your design changes until the last step. The whole import is one step to undo, and a [version](versions.md) from before is kept. You can also drop files straight on the drawing. Several files are taken one after another.

NexMap looks at what is in a file, not at its name. It reads only what is on your computer, and fetches nothing.

## What the list tells you

| Word | Meaning |
| --- | --- |
| **New** | Not in your design yet. |
| **Changed** | Fills in something your design leaves open. |
| **Conflict** | Your design says something else. These are never ticked for you. Tick one to replace what is there. In a table of devices: one of that name is there already. Tick it to add a second one. |

Lines that look like passwords are left out and named, each with a box to keep it. See [Passwords in a design](privacy.md#passwords-in-a-design).

**Left out** says what NexMap could not use, and why. **Worth knowing** lists what does come in, but with a remark: a type that NexMap does not know, or fewer devices than the row asks for. Both are in the order of your file. Read them before you import.

## What it reads

| Kind | Files | What comes in |
| --- | --- | --- |
| Spreadsheet | `.xlsx`, `.csv`, `.tsv`, or rows copied from a spreadsheet | Devices, links, ports, rack cables, subnets or VLANs: see [Import a spreadsheet](import-spreadsheets.md). What runs on your machines: see [Import a table of services](import-services.md) |
| Command output | `.txt`, `.log`, or pasted | Neighbours, ports, VLANs, addresses, models: see [Import from switches and routers](import-from-devices.md) |
| Visio | `.vsdx` | Shapes, connectors, frames and text |
| draw.io | `.drawio`, `.xml` | Shapes and connectors |
| GraphML | `.graphml` | Nodes and edges |
| Nmap | `.xml`, from `nmap -oX` | Hosts that were up |
| NetBox | `.json`, a list of devices or of ports from its API | Devices with their name, role, model, maker, site and address, or [ports](#netbox) for devices you have |
| Topology JSON | `.json` | Devices with their ports, and links |
| Picture | PNG, JPG, WebP, GIF, SVG | [A picture under the drawing](notes-and-zones.md#put-a-picture-under-the-drawing) |

A `.nexmap` project is opened, not imported. If you open a file of another kind as a project, NexMap says what it is and offers to import it into a new one. An older `.xls` workbook has to be saved as CSV first.

### Visio

NexMap reads each page, and works out what the shapes are from the names of their stencils.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/visio-dark.webp"><img src="images/visio-light.webp" alt="A Visio drawing being imported: its pages to tick, and a list of what each kind of shape is taken for"></picture>

- Tick the **Pages** you want.
- Under **What the shapes are**, correct a guess, or choose **Leave out**.
- **Frames and loose text** brings in frames as zones, and text as notes.

Not read: colours, shapes' own looks, macros and embedded objects. Older `.vsd` files and files with a password have to be saved as an ordinary `.vsdx` in Visio first.

### draw.io

Every page's shapes become devices, and stand as they do in draw.io, only with room for their names. A frame that holds other shapes becomes a zone, and words by themselves a note. All pages are joined in one drawing, one below the other. Connectors that are not attached at both ends are left out. A shape with the name of a device in your design is that device: it is not added again, and gets the links that it does not have. An address below a name becomes the address. If your design has another one, that is a **Conflict**, and is not ticked. If NexMap finds no shapes, the file is probably compressed. In draw.io, turn off **File**, **Properties**, **Compressed**, and save it again.

### Nmap

A scan gives a device for each host, with its name and address. It does not say how they are joined, so you draw the links yourself.

### NetBox

Import the list of devices first (`/api/dcim/devices/`), and then the lists of ports: `interfaces`, `console-ports`, `power-ports`, `power-outlets`, `front-ports` and `rear-ports`. Each port goes to the device it names, with its connector, speed, VLAN and description. Virtual ports are left out. The API gives a page at a time, so add `?limit=1000` to the address.

If a device in a file has a list `interfaces` or `ports` of its own, those come in with it.

### Topology JSON

A simple form for your own scripts:

```json
{
  "devices": [
    { "name": "core-1", "type": "switch", "ip": "10.20.0.2", "vendor": "Example" },
    { "name": "door-cam", "type": "camera", "notes": "Above the entrance", "ports": [{ "name": "eth0", "type": "RJ45" }] }
  ],
  "links": [{ "source": "core-1", "target": "door-cam" }]
}
```

`type` takes the same words as a [spreadsheet](import-spreadsheets.md#words-for-types). Links go by name.

## When nothing comes in

| Message | What to do |
| --- | --- |
| NexMap does not recognise this file | Check that it is one of the kinds above. |
| The table has no headings | Put a line with the names of the columns on top. |
| The names of the columns were taken from the wrong line | Choose the right one under **The names of the columns are in**. |
| This is 34 MB. Imports can be up to 20 MB | Split the file. |
| This is a NexMap project | Choose **Open the project**. |
| Nothing new in it | Your design has all of it already. |

More limits are in [Limits](limits.md#importing).
