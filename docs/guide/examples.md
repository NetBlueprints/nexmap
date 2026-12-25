# Start from a ready-made design

NexMap comes with twelve small designs. Each is an ordinary drawing that you can change, with addresses and VLANs filled in where that makes sense. All names and addresses in them are invented.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/startnetwork-dark.webp"><img src="images/startnetwork-light.webp" alt="The window New network diagram, with Blank and a small drawing of each ready-made design"></picture>

## Begin a new project with one

1. Choose **New project**, or press <kbd>Ctrl</kbd>+<kbd>N</kbd> (<kbd>Cmd</kbd>+<kbd>N</kbd> on a Mac).
2. Choose **Network diagram**. Or run **New network diagram**, which goes straight here.
3. Choose a design. It opens as a project of its own.

An empty drawing also offers six of them under **Or start from**.

## Add one to a drawing

1. Press <kbd>Ctrl</kbd>+<kbd>K</kbd> and type its name, or the word `insert`.
2. Choose it under **Insert a template**.

It lands beside what you have drawn, and is one step to undo. NexMap also keeps a [version](versions.md) of the design from before.

## The designs

| Name | What it shows |
| --- | --- |
| Home network | One router with wired and Wi-Fi devices. |
| Home lab | Firewall, managed switch and a virtual machine host, with home and lab kept apart. |
| Small office | One switch carrying staff, voice and guest VLANs behind a firewall. |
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
