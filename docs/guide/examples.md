# Start from a ready-made design

NexMap comes with twelve small designs. Each is an ordinary drawing that you can change, with addresses and VLANs filled in where that makes sense. All names and addresses in them are invented.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/startnetwork-dark.webp"><img src="images/startnetwork-light.webp" alt="The window New network diagram, with Blank and a small drawing of each ready-made design"></picture>

## New to NexMap? Find the mistake

**Find the mistake** is a small office with one real mistake in it. A card over the drawing takes you through it in four steps: see that something was found, go to it, put it right, and watch the verdict turn to **All clear**. It takes about two minutes, with the mouse or only the keyboard.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/mistake-dark.webp"><img src="images/mistake-light.webp" alt="A small office with a card over it that says what is wrong with PC-2, and the field to put right in the inspector"></picture>

1. Choose **New project**, then **New to NexMap?**. It is also the last card among the ready-made designs, and the command **Find the mistake: a guided example**.
2. Do what the card says. Its button takes you to the next step, and so does <kbd>Enter</kbd>.

Close the card whenever you like. What you have is an ordinary project, to keep, change or delete.

## Begin a new project with one

1. Choose **New project**, or press <kbd>Ctrl</kbd>+<kbd>N</kbd> (<kbd>Cmd</kbd>+<kbd>N</kbd> on a Mac).
2. Choose **Network diagram**. Or run **New network diagram**, which goes straight here.
3. Choose a design. It opens as a project of its own.

An empty drawing also offers seven of them under **Or start from**.

## Add one to a drawing

1. Press <kbd>Ctrl</kbd>+<kbd>K</kbd> and type its name, or the word `insert`.
2. Choose it under **Insert a template**.

It lands beside what you have drawn, and is one step to undo. NexMap also keeps a [version](versions.md) of the design from before.

## The designs

| Name | What it shows |
| --- | --- |
| Home network | One router with wired and Wi-Fi devices. |
| Small shop | A router with a till, two computers, a printer, a camera and Wi-Fi. No addresses, no VLANs. |
| Home lab | Firewall, managed switch and a virtual machine host, with home and lab kept apart. |
| Small office | One switch carrying staff, voice and guest VLANs behind a firewall. A project that begins with it has a [floor](whereabouts.md) too, with a plan and most things where they stand. |
| Redundant office | Two providers, firewalls and core switches, so any one of them can fail. |
| Three-tier campus | Core, distribution and access switches for two buildings. |
| Head office and branches | Three branch sites reaching head office over a carrier network. |
| Hotel Wi-Fi | Controller-managed access points with guests kept away from the front desk. |
| Cameras and doors | Cameras, a recorder and door controllers on their own VLANs. |
| Public services (DMZ) | Web and mail servers between two firewalls, away from the internal network. |
| Leaf and spine | Two spines, four leaves and servers with two uplinks each. |
| Three-tier application | Load balancers, web, application and database servers, two of each. |
| Office and cloud | An office joined to a cloud network over a VPN. |

> [!TIP]
> These designs are also a good way to learn. Open **Redundant office** and run a [stress test](health-and-tests.md#stress-test) to see how a second path helps. Then do the same with **Small office**.

## Make your own

Any project can be a starting point. In the project library, right-click it and choose **Duplicate**. The copy is a project of its own, with none of the first one's history.

For a team, keep a project with your usual layers, VLANs and [rules](rules.md) in it, and duplicate that. [Rack designs](rack-designer.md#start-a-rack-design) have ready-made ones too, and **Clone this rack** copies one you made.
