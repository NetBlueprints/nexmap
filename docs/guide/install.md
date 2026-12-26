# Install NexMap

Get the newest version from the [download page](https://github.com/NetBlueprints/nexmap/releases/latest). It is free, and there is no account to make.

## Pick the right file

The names of the files hold the version, such as `nexmap-0.4.0-windows-x86_64-setup.exe`.

| Your computer | File | Needs |
| --- | --- | --- |
| Windows | `...-windows-x86_64-setup.exe` | Windows 11, or Windows 10 version 1803 or newer, 64-bit Intel or AMD |
| Mac | `.dmg` | macOS 15 or newer, Apple silicon (M1 or later) |
| Ubuntu, Debian, Mint, Pop!_OS | `.deb` | Ubuntu 22.04 or Debian 12, or newer |
| Fedora, openSUSE | `.rpm` | A current version |
| Arch, CachyOS, Manjaro | `.pkg.tar.zst` | 64-bit Intel or AMD |
| Any Linux | `.AppImage` or `.flatpak` | See below |
| Linux without installing | `.tar.gz` | See below |

On Linux there are files for `x86_64` (Intel and AMD) and `aarch64` (ARM). The Arch package is for `x86_64` only. The AppImage and the archive need the C library (glibc) 2.35 or newer, as in Ubuntu 22.04.

NexMap draws with the graphics card. Windows can do without one, a little slower. On Linux that takes a Vulkan driver, which most systems have. If the window stays empty or does not open, see [Troubleshooting](troubleshooting.md#nexmap-does-not-open).

## Windows

1. Edge may say that the file **isn't commonly downloaded**, because the installer is not signed yet. Point at the file in the list of downloads and choose the three dots, then **Keep**. Choose the arrow beside **Delete**, then **Keep anyway**.
2. Open the `.exe` file. If you used another browser, Windows may say **Windows protected your PC**. Choose **More info**, then **Run anyway**.
3. Choose **Install for me only**, or **Install for all users**. Only the second needs an administrator.
4. Follow the steps. NexMap is then in the Start menu, and `.nexmap` files open with it.

## Mac

1. Open the `.dmg` file and drag NexMap onto **Applications**.
2. Open NexMap from Applications. macOS says **"NexMap" Not Opened**, because the app is not signed by Apple yet. Choose **Done**, and not **Move to Trash**.
3. Open **System Settings**, then **Privacy & Security**. Scroll down to **Security**. Beside "NexMap" was blocked, choose **Open Anyway**.
4. macOS asks once more. Choose **Open Anyway** again, and give the password of your Mac.

You do this once. Always open NexMap from Applications and not from the disk image. Otherwise it cannot replace itself with a new version later.

## Linux packages

Install the file you downloaded with your package tool. Change the name to that of your file.

```sh
sudo apt install ./nexmap-0.4.0-linux-x86_64.deb
sudo dnf install ./nexmap-0.4.0-linux-x86_64.rpm
sudo zypper install ./nexmap-0.4.0-linux-x86_64.rpm
sudo pacman -U nexmap-0.4.0-linux-x86_64.pkg.tar.zst
```

The app is then in your menu, `.nexmap` files open with it, and `nexmap` works in a terminal.

## AppImage

An AppImage is one file that needs no installing. Keep it in a folder you may change, so that NexMap can replace it with a newer one.

```sh
chmod +x nexmap-0.4.0-linux-x86_64.AppImage
./nexmap-0.4.0-linux-x86_64.AppImage
```

## Flatpak

```sh
flatpak install ./nexmap-0.4.0-linux-x86_64.flatpak
flatpak run xyz.nexmap.NexMap
```

The Flatpak is closed off more than the others. It has no network at all, so it cannot look for new versions: get them from the download page. It can see your Documents folder. Files elsewhere reach it only through the system's own file chooser.

## Check the download

Each release has a file called `SHA256SUMS` with the checksum of every download. To compare, put it in the same folder and run:

```sh
sha256sum --ignore-missing -c SHA256SUMS
```

On a Mac the command is `shasum -a 256 -c SHA256SUMS`. It also complains about the files you did not download. That is fine as long as yours says OK.

## The first time you open it

NexMap shows a short opening. Press and hold the light in the middle, or choose **Skip**. Then it asks four things: what to call you, what you would like to make, what it is for, and how the app should look. From the second and third answers it makes a first design to suit: a network diagram, a rack design or both.

Your name appears on drawings you export. It never leaves this computer. You can change every answer later in [Settings](settings.md), and see the opening again there.

Next: [Make your first project](getting-started.md).
