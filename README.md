<p align="center"><img src="packaging/icon.svg" width="88" alt=""></p>
<h1 align="center">NexMap</h1>
<p align="center">Draw your network. See it think.</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark.png">
    <img src="docs/images/hero-light.png" alt="The network editor: a small office network coloured by VLAN, with a device library on the left and details on the right">
  </picture>
</p>

NexMap is a free desktop app for designing networks and server racks on Linux,
macOS and Windows. It understands what you draw: it checks addresses, finds
single points of failure and shows what would break, while you work.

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
