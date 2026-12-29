# Checks

NexMap checks your design as you work: addresses, subnets, VLANs, links, ports, places and racks. It is advice. Nothing stops you from saving or exporting a design with errors in it.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/checks-dark.webp"><img src="images/checks-light.webp" alt="The Checks panel: errors and warnings, each with a button that puts it right, and one that makes a task of it"></picture>

## See what was found

The bottom left of the window says **All clear**, or how many errors and warnings there are. Click it to open **Checks**. The command is **Show problems**.

When gear in a rack has no power, it says that in place of **All clear**, and a click shows you the gear. The inspector says it under **Next**.

| Kind | What it means |
| --- | --- |
| **Error** | Something is definitely wrong, such as one address on two devices. |
| **Warning** | Probably a mistake, or a risk worth a look. |
| **Note** | Good to know, and often fine. |

The buttons at the top show only one kind. Click a finding to go to what it is about: the device on the drawing and the very field in the inspector, or the row in a table. If it is about several things, click again for the next one.

Findings also show in the inspector, on the device or link they are about. With nothing selected, **Next** in the inspector lists the first four.

[Every finding explained](findings.md) says what each means and what to do.

## Put it right

Many findings have a button.

| Button | What it does |
| --- | --- |
| **Resolve** | Gives new addresses to all but one of the devices that share one |
| **Add subnet** | Adds a /24 round an address that is in no subnet |
| **Set gateway** | Fills in a gateway |
| **Name it** | Gives a device a name |
| **Rename copies** | Numbers devices with the same name |
| **Unassign port** | Lets go of a port that is gone |
| **Remove link** | Takes away a link with a loose end |
| **Make it a trunk** | For an access link that carries several VLANs |
| **Renumber copies** | Gives VLANs with one number their own |

Each is one step to undo.

[<picture><source media="(prefers-color-scheme: dark)" srcset="images/film-find-a-mistake-dark.webp"><img src="images/film-find-a-mistake-light.webp" alt="Film, no sound: one address on two devices is found and put right with a button, and a gateway is filled in"></picture>](https://nexmap.xyz/docs/desktop/checking-your-design/#film-find-a-mistake)

## Do it later

**Make a task** beside a finding puts it on the list of the project. NexMap ticks the task by itself once the design is right. See [Make a task of what NexMap finds](tasks.md#make-a-task-of-what-nexmap-finds).

## Fix many at once

Choose **Fix what is safe**. NexMap works out everything it can put right without a decision from you, and shows you each change. Nothing happens until you choose to make the changes. One undo takes them all back, and a [version](versions.md) from before is kept.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/checksfix-dark.webp"><img src="images/checksfix-light.webp" alt="The window that lists every change Fix what is safe would make, before it makes them"></picture>

It never deletes anything, and never touches what needs a decision, such as two subnets that overlap.

## What Checks does not show

- **Single points of failure** and other risks are in **Health**: see [Failures and paths](health-and-tests.md). A design can be All clear and still depend on one switch.
- **Your own rules** are in **Rules**: see [Rules in plain words](rules.md).
- **Power, weight and cabling** of racks are among the rack designer's suggestions: see [What to do next with a rack](rack-checks.md).

The checks look only at what you drew. NexMap does not contact your devices, and cannot know what is set up on them.
