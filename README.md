<p align="center"><img src="packaging/icon.svg" width="88" alt=""></p>
<h1 align="center">NexMap</h1>
<h3 align="center">Free, open source network design and rack planning software</h3>
<p align="center">Draw your network. See it think.</p>

<p align="center">
  <a href="https://github.com/NetBlueprints/nexmap/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/NetBlueprints/nexmap?style=flat-square&color=2f6bff&label=release"></a>
  <a href="https://github.com/NetBlueprints/nexmap/actions/workflows/ci.yml"><img alt="Build and test" src="https://img.shields.io/github/actions/workflow/status/NetBlueprints/nexmap/ci.yml?branch=main&style=flat-square&label=tests"></a>
  <a href="LICENSE"><img alt="MIT licence" src="https://img.shields.io/badge/licence-MIT-0bb4d4?style=flat-square"></a>
  <a href="#get-it"><img alt="For Windows, macOS and Linux" src="https://img.shields.io/badge/for-Windows%20%7C%20macOS%20%7C%20Linux-555555?style=flat-square"></a>
  <a href="https://apps.microsoft.com/detail/9n696c7gwktl"><img alt="In the Microsoft Store" src="https://img.shields.io/badge/Microsoft%20Store-get%20it-0078d4?style=flat-square"></a>
  <img alt="Works offline, no account" src="https://img.shields.io/badge/works%20offline-no%20account-7a5cff?style=flat-square">
  <img alt="Written in Rust" src="https://img.shields.io/badge/written%20in-Rust-b7410e?style=flat-square">
</p>

<p align="center">
  <a href="#get-it"><b>Download</b></a> ·
  <a href="https://nexmap.xyz/app/">Try it in the browser</a> ·
  <a href="https://nexmap.xyz/docs/desktop/films/">Watch the films</a> ·
  <a href="https://nexmap.xyz/docs/desktop/">Guide</a> ·
  <a href="https://nexmap.xyz/">Website</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark.png">
    <img src="docs/images/hero-light.png" alt="The network editor: a small office network coloured by VLAN, with a device library on the left and details on the right">
  </picture>
</p>

NexMap is a free network diagram and server rack designer for Windows, macOS and
Linux. It understands what you draw: it checks addresses, finds single points of
failure and shows what would break, while you work. It is for a home lab as well as an
office or a data centre, and it works without an account or a connection.

| Draw | Check | Hand over |
| --- | --- | --- |
| Network diagrams, flat, in 3D or as a blueprint | Clashing addresses, subnets and VLANs | PDF, PNG, SVG and interactive HTML |
| Floor plans with every device at its place | What a device is joined to, through each patch panel | A page for each floor, with a scale bar |
| Server racks with real ports, cables and power | Single points of failure, and what a failure takes down | Cable labels, parts lists and full documentation |
| From Visio, draw.io, spreadsheets, NetBox or the output of your switches | Rules you write in plain words | Starter configurations for your devices |

> [!IMPORTANT]
> NexMap is new and has not reached version 1.0. Keep copies of work you care about.

## Get it

**[Download the latest version](https://github.com/NetBlueprints/nexmap/releases/latest)**

| System | File |
| --- | --- |
| Windows 11, or Windows 10 from version 1809 | **[NexMap in the Microsoft Store](https://apps.microsoft.com/detail/9n696c7gwktl)**, or `.exe`, which also runs on version 1803 |
| macOS 15 or newer, Apple silicon | `.dmg` |
| Ubuntu, Debian, Mint, Pop!_OS | `.deb` |
| Fedora, openSUSE | `.rpm` |
| Arch, CachyOS, Manjaro | `.pkg.tar.zst` |
| Any Linux | `.AppImage` or `.flatpak` |

> [!NOTE]
> **The Microsoft Store can be behind.** New versions are sent there by hand, so they arrive later
> than here, and some are skipped. Sorry about that. If enough people use the Store version and ask
> for it, this may become automatic. For every version as soon as it is out, use the `.exe`.

The Windows installer and the macOS version are not signed yet, so the system warns you the first
time. The release notes say how to open them.

## Read the guide

**[The user guide](docs/guide/index.md)** covers everything in the app, from the first
drawing to racks, checks, imports and what to do when something goes wrong. It is on
the [website](https://nexmap.xyz/docs/desktop/) too, and the app's Help opens it there.

## Help test it

I can't test every version of the app on every system. If something doesn't work for
you, please [report it](https://github.com/NetBlueprints/nexmap/issues/new/choose) and
say which system and which file you used. Every report makes NexMap better. Fixes are
just as welcome: see [CONTRIBUTING.md](CONTRIBUTING.md).

## What it does

**See what breaks before it does.** Fail any device and watch who loses their
connection, and which backup paths take over.

![A stress test: one switch has failed and eight devices are cut off](docs/images/stress-test.png)

**Plan the racks too.** Place realistic gear, cable it port to port, and see what
goes dark if a power feed fails.

![Three racks with cabling, showing which units lose power when feed A fails](docs/images/racks.png)

**Walk round them.** See the same racks in 3D, open them up and follow each cable.

![A rack in 3D, seen from the front, with coloured cables running through its managers](docs/images/racks-3d.png)

**Know where everything stands.** Put the plan of a floor under it, from a PDF, a scan or a
photo. Draw the rooms, drag every device to its place, and find each one again by its name,
its address or its serial number.

![A floor of an office with its plan: rooms, desks, a camera and two racks where they stand](docs/images/whereabouts.png)

**Keep every project in order.** Folders, tags, tasks, milestones and versions, and
one search across every device in every design. If the app or the computer stops,
your unsaved work is there when you come back.

![The project library: what needs doing, what needs attention, and recent projects](docs/images/library.png)

**Hand it over.** Export pictures, PDF, full documentation, printable cable labels
and starter device configurations. Import spreadsheets, Visio and draw.io files,
scans, or what your switches print.

![The export window with a preview of a network diagram](docs/images/export.png)

It also checks rules you write in plain words and can fix what breaks them, traces
whether one device can reach another, plans subnets, compares versions, and draws
your network flat, in 3D or as a blueprint.

## Questions people ask

**Is NexMap really free?** Yes. It is open source under the MIT licence. There is no paid
version, no trial and no account.

**Does it work offline?** Yes. Your designs are files on your own computer, and nothing is
uploaded.

**Can it open my Visio or draw.io diagrams?** It imports `.vsdx` and draw.io files, and also
spreadsheets, NetBox exports, network scans and what your switches print. The guide says
[what each import brings along](docs/guide/import.md).

**Does it scan or monitor my network?** No. It is for planning and documenting. It never
connects to your devices.

**Is there a version for the browser?** Yes, [the web app](https://nexmap.xyz/app/), with a
[repository of its own](https://github.com/NetBlueprints/nexmap-web).

## Private by design

No account, no cloud and no telemetry. NexMap connects to one place only: GitHub, to
look for and fetch new versions. It does so when you ask, or once a day if you agree to
that, and it sends nothing about you or your designs. The Flatpak and the version from the Microsoft Store do not connect at all.
Your designs are ordinary `.nexmap` files on your own computer. A file you save today
will open in every later version: [docs/FORMAT.md](docs/FORMAT.md) says how that is
kept. The [web version](https://github.com/NetBlueprints/nexmap-web) has project files of
its own, and the two kinds do not work with each other.

## Build it

NexMap is written in Rust and draws with the GPU through
[gpui-kit](https://gpui-kit.com). You need Rust 1.100 or newer and CMake.

| System | Also needed |
| --- | --- |
| Linux | `clang`, and development packages for fontconfig, Wayland, xkbcommon-x11, x11-xcb, zstd and ALSA. See [the build workflow](.github/workflows/ci.yml) for the exact names on Ubuntu. A Vulkan or OpenGL driver to run it. |
| macOS 15 or newer | Xcode Command Line Tools |
| Windows 10 or newer | Visual Studio 2022 Build Tools with "Desktop development with C++" |

```sh
cargo run --release -p nexmap-app
```

## Find your way around

[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) explains how the code is laid out
and the rules it follows. [CONTRIBUTING.md](CONTRIBUTING.md) explains how to
send a change.

## Licence

[MIT](LICENSE). The Geist typeface is included under the
[SIL Open Font License](crates/app/assets/fonts/OFL.txt).
