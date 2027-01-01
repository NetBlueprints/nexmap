# Install NexMap

Get the newest version from the [download page](https://github.com/NetBlueprints/nexmap/releases/latest), or on Windows from the [Microsoft Store](#from-the-microsoft-store). It is free, and there is no account to make.

## Pick the right file

The names of the files hold the version, such as `nexmap-0.9.0-windows-x86_64-setup.exe`.

| Your computer | File | Needs |
| --- | --- | --- |
| Windows | `...-windows-x86_64-setup.exe` | Windows 11, or Windows 10 version 1803 or newer, 64-bit Intel or AMD |
| Mac | `.dmg` | macOS 15 or newer, Apple silicon (M1 or later) |
| Ubuntu, Debian, Mint, Pop!_OS | `.deb` | Ubuntu 22.04 or Debian 12, or newer |
| Fedora, openSUSE | `.rpm` | A current version |
| Arch, CachyOS, Manjaro | `.pkg.tar.zst` | 64-bit Intel or AMD |
| Any Linux | `.AppImage` or `.flatpak` | See [AppImage](#appimage) and [Flatpak](#flatpak) |
| Linux without installing | `.tar.gz` | See [Without installing](#without-installing) |

On Linux there are files for `x86_64` (Intel and AMD) and `aarch64` (ARM). The Arch package is for `x86_64` only. The AppImage and the archive need the C library (glibc) 2.35 or newer, as in Ubuntu 22.04.

Two processor cores, 4 GB of memory and 200 MB of free disk space are enough. The Flatpak needs about 1.3 GB if your computer has none of the parts it shares with other Flatpaks. NexMap draws with the graphics card, or the graphics part of the processor. It also runs without one: diagrams, racks from the front and lists stay usable, but turning racks in 3D is slow. On Linux it uses Vulkan, or OpenGL where there is no Vulkan driver. If the window stays empty or does not open, see [Troubleshooting](troubleshooting.md#nexmap-does-not-open).

## Windows

### From the Microsoft Store

For Windows 11, or Windows 10 version 1809 or newer.

1. Open **[NexMap in the Microsoft Store](https://apps.microsoft.com/detail/9n696c7gwktl)**, or open **Microsoft Store** from the Start menu and search for **NexMap**, by Net Blueprints.
2. Choose **Get**. There is no warning and no question for an administrator.

NexMap is then in the Start menu, `.nexmap` files open with it, and Windows installs new versions once the Store has them. The Store counts one higher in front: version 0.9.0 is 1.9.0 there. **Help**, **About** has NexMap's own number.

**The Store can be behind.** New versions are sent to the Store by hand, so they arrive there later than on the download page, and some are skipped. Sorry about that. If enough people use the Store version and [ask for it](https://github.com/NetBlueprints/nexmap/issues), this may become automatic. If you want every version as soon as it is out, use the installer below.

Apart from that it is the same app as the one below. You can change from one to the other, or have both: see [The Store and the installer](update.md#the-store-and-the-installer).

### With the installer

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
sudo apt install ./nexmap-0.9.0-linux-x86_64.deb
sudo dnf install ./nexmap-0.9.0-linux-x86_64.rpm
sudo zypper install --allow-unsigned-rpm ./nexmap-0.9.0-linux-x86_64.rpm
sudo pacman -U nexmap-0.9.0-linux-x86_64.pkg.tar.zst
```

The packages are not signed yet. openSUSE refuses those unless you say `--allow-unsigned-rpm`. Without it, zypper says **Package header is not signed!** and asks **Abort, retry, ignore?**, and only `i` goes on. You can [check the download](#check-the-download) first.

The app is then in your menu, `.nexmap` files open with it, and `nexmap` works in a terminal.

## AppImage

An AppImage is one file that needs no installing. Keep it in a folder you may change, so that NexMap can replace it with a newer one. An updated file keeps its old name, so the number in the name may no longer be the version: **Help**, **About** has that.

```sh
chmod +x nexmap-0.9.0-linux-x86_64.AppImage
./nexmap-0.9.0-linux-x86_64.AppImage
```

Nothing is installed, so NexMap is not in your menu and `.nexmap` files do not open with it. Some docks, such as that of GNOME, show a plain icon for the same reason.

## Flatpak

```sh
flatpak install ./nexmap-0.9.0-linux-x86_64.flatpak
flatpak run xyz.nexmap.NexMap
```

The Flatpak is closed off more than the others. It has no network at all, so it cannot look for new versions: get them from the download page. It can see your Documents folder. Files elsewhere reach it only through the system's own file chooser. After an export NexMap names the folder, if your system tells it which one that was. If not, it says **In the folder you chose**.

## Without installing

The archive holds NexMap in folders called `usr`, so give it a folder of its own. The program is `usr/bin/nexmap` in there.

```sh
mkdir nexmap
tar -xzf nexmap-0.9.0-linux-x86_64.tar.gz -C nexmap
./nexmap/usr/bin/nexmap
```

You can move the folder anywhere. As with the AppImage, NexMap is not in your menu and `.nexmap` files do not open with it. To remove it, delete the folder.

## Check the download

Each release has a file called `SHA256SUMS` with the checksum of every download. To compare, put it in the same folder and run:

```sh
sha256sum --ignore-missing -c SHA256SUMS
```

On a Mac the command is `shasum -a 256 -c SHA256SUMS`. It also complains about the files you did not download. That is fine as long as yours says OK.

## The first time you open it

NexMap shows a short opening and then asks two things: what you would like to make, and what it is for. There is nothing to do before that. A click or any of <kbd>Enter</kbd>, <kbd>Space</kbd> and <kbd>Esc</kbd> goes on sooner.

Click an answer, or choose it with the arrow keys and press <kbd>Enter</kbd>. The first answers are a good start, so <kbd>Enter</kbd> alone will do. NexMap makes a first design to suit: a network diagram, a rack design, both, or [what runs](services.md) on your machines. With **A floor plan** it asks for the file of your plan instead, and you begin on [a floor of your own](whereabouts.md). **Skip** takes you to your library, which is empty, and makes nothing.

A moment later a [short tour](help.md#take-the-tour) begins. It never gets in the way, and <kbd>Esc</kbd> ends it.

The opening makes no sound. If your computer asks for less motion, or has no graphics card, the first question is there at once. If it asks for less motion, the last question is how much may move. NexMap is light or dark as your computer is. You can change that in [Settings](settings.md), give the name that goes on your exports, and see the opening again.

Next: [Make your first project](getting-started.md).
