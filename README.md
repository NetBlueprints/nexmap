<h1 align="center">NexMap</h1>

<p align="center">Draw your network. See it think.</p>

NexMap is a desktop app for designing networks and server racks. It understands
what you draw: it checks addresses, finds single points of failure and tells you
what would break, while you work.

It runs on Linux, macOS and Windows, is written in Rust, and draws with the GPU
through [gpui-kit](https://gpui-kit.com).

> [!IMPORTANT]
> NexMap is in early development. There is no release yet, and parts of the app
> are not connected to the interface.

## Private by design

No account, no cloud and no telemetry. The app never opens a network connection.
Your designs are ordinary `.nexmap` files on your own computer, and files from
the [web version](https://github.com/pateldev2511/NexMap) open here.

## Build it

You need Rust 1.100 or newer and CMake.

| System | Also needed |
| --- | --- |
| Linux | `clang`, and development packages for fontconfig, Wayland, xkbcommon-x11, x11-xcb, zstd and ALSA. See [the build workflow](.github/workflows/ci.yml) for the exact names on Ubuntu. A Vulkan driver to run it. |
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
