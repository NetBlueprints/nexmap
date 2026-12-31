# Troubleshooting

Find what you see, and try the steps in order. If nothing helps, [report it](help.md#report-a-problem). Every report makes NexMap better.

## NexMap does not open

**Version 0.4.0 says that a secure connection to GitHub could not be made, on a new Windows.** [Download the newest version](https://nexmap.xyz/#download) and install it over the old one. From 0.5.0 on, NexMap asks Windows itself whom to trust.

**"VCRUNTIME140.dll was not found" on Windows.** Versions before 0.4.0 needed a library that a new Windows does not have. [Download the newest version](https://nexmap.xyz/#download) and install it over the old one. Your projects stay.

**"The NexMap you had before is still open."** The first time you open NexMap from the Microsoft Store, it brings along what a NexMap from the installer has. For that the other one has to be closed. Close all its windows, then choose **Retry**.

**Windows says it protected your PC, or macOS says it cannot check the app.** That is expected, as the app is not signed yet. [Install NexMap](install.md) says what to choose. NexMap [from the Microsoft Store](install.md#from-the-microsoft-store) opens without a warning.

**"NexMap could not open its window".** NexMap says this when the graphics of the computer cannot be started. Your projects are safe.

1. Update the driver of your graphics card. On Windows, take it from the maker of the card or computer, or from Windows Update. On Ubuntu, Debian and Fedora, install `mesa-vulkan-drivers`, which serves most Intel and AMD cards.
2. Start the computer again, and open NexMap.
3. If you reach the computer from another one, try it at the computer itself. Some remote connections have no graphics.

If it still says so, [tell us](https://github.com/NetBlueprints/nexmap/issues/new/choose) which graphics card you have.

**Smart App Control blocks it on Windows 11.** This part of Windows can stop apps that are not signed, and NexMap is not signed yet. Unlike **Windows protected your PC**, it has no **Run anyway**, and Windows cannot make an exception for one app. Get NexMap [from the Microsoft Store](install.md#from-the-microsoft-store) instead: that one is signed, by Microsoft. Smart App Control can be turned off in **Windows Security**, under **App & browser control**, but then it no longer protects you from other apps either, and Windows may not let you turn it on again. We do not advise it for NexMap alone.

**On Linux, nothing happens.** If the graphics cannot be started, NexMap says so in a small window that offers this page, or in a notification, and then the page opens by itself. A system that has nothing for either shows nothing. Start NexMap in a terminal then and read what it says: `nexmap`, or the path of the AppImage.

- *Permission denied*: make the AppImage runnable with `chmod +x`.
- *GLIBC_2.35 not found*, or similar: your system is too old for this file. Try the Flatpak.
- Something about a graphics adapter: NexMap found neither Vulkan nor OpenGL. Install the driver for your graphics card. On Debian and Ubuntu, `mesa-vulkan-drivers` serves most Intel and AMD cards. For NVIDIA, install its own driver.

**It opened before, and does not since an update.** See [If a new version does not open](update.md#if-a-new-version-does-not-open).

## There is no sound on Linux

Look under [Sound and motion](settings.md#sound-and-motion) in Settings first. If NexMap finds no sound device, it stays quiet and says so once in the terminal: `nexmap: there is no sound`. Everything else works.

## The window is empty, or flickers

This is nearly always the graphics driver. Update it, and start the computer again. On Linux, try the other kind of session, X11 instead of Wayland, to see whether it helps. Tell us which card and driver you have: **Report a problem** fills that in.

## NexMap is slow

- Zoom in. Only what is in view is drawn.
- Turn off **Show link labels** and **Show ports** in [Settings](settings.md#canvas).
- In 3D, show one rack instead of the row, and turn cables off.
- Racks with many details that fill a large screen in 3D are the one case where a separate graphics card helps. Without one, a smaller window helps too.
- Look in **Report a problem**, under **About your computer**. If **Graphics** says *drawn by the processor*, your graphics driver is missing.

Working out some things takes a few seconds in a very large design. NexMap says so, and you can cancel.

## A file does not open

| What you see | What it means, and what to do |
| --- | --- |
| It asks for a password | Only the password opens it. [A lost one cannot be recovered.](passwords.md) |
| That password does not open it | Check Caps Lock and the keyboard's language. If the file came from someone else, ask for it again. |
| This looks like a web project, or it was made with the web app | See [Desktop and web projects](files.md#desktop-and-web-projects). |
| A newer version saved it | [Update NexMap](update.md). |
| This project is open in another NexMap window | Only one window at a time can change a project. Go on in that window, or close the project there. |
| The file could not be found | It was moved or deleted. In the library, choose **Find it**. |
| It opened with repairs | The file was damaged. Look over your design. The file as it was is kept beside it. |

If a double-click opens another program, right-click the file and choose NexMap to open it with. In NexMap, **Open a file** always works.

**On Linux, no window for files opens at all**, neither to open nor to save. NexMap asks the system for it, and some systems have no such service. Install `xdg-desktop-portal` and the part of it for your desktop, such as `xdg-desktop-portal-gnome`, `xdg-desktop-portal-kde` or `xdg-desktop-portal-gtk`. Then sign out and in again.

**NexMap may not read that folder** is what the Flatpak says when you drop a file from outside your Documents folder. Nothing is wrong with the file. Choose **Open a file**, or **Choose a file** for a logo: a file that you pick in the window of the system reaches the Flatpak from anywhere. To drop files too, put them in Documents first.

## A project is not in the library

1. Choose **All projects**, and **Clear** any filter.
2. Look under **Trash**.
3. Press <kbd>F5</kbd> for **Look for files again**.
4. Is the file in the [library folder](library.md#the-library-folder)? If it is elsewhere, use **Open a file**.

Files from the web app, and those NexMap could not read, are left out. A message says so.

## A file could not be saved

- *You do not have permission*: the folder or file is read-only. Save it somewhere else. The Flatpak sees only your Documents folder.
- *There is not enough space*: make room and save again. The file from before is unchanged.
- *Your latest changes are not protected against a crash*: they are only in this window, often because the disk is full. NexMap tries again every few seconds, and the message goes when they are safe. Until then it asks before you leave the design.
- *The file has changed*: see [The file has changed](saving.md#the-file-has-changed).

Your work is safe meanwhile, as long as the bottom left does not say otherwise.

## My edit was taken back

An [enforced rule](rules.md#enforce-a-rule) forbids it. The message says which. Choose **Make it anyway**, or switch off **Enforce** in Rules.

## I cannot move or delete something

It is locked, or its layer is. Right-click it and choose **Unlock**, or click the padlock of the layer.

## A device is not on the drawing

- Its [layer](arranging.md#layers) may be hidden.
- It may be far away. Press <kbd>Ctrl</kbd>+<kbd>F</kbd> (<kbd>Cmd</kbd>+<kbd>F</kbd> on a Mac) and type its name.
- Gear from the rack designer waits there until you [put it on the diagram](rack-designer.md#put-rack-gear-on-the-diagram).

## A shortcut does nothing

Single letters work only while the drawing has the keyboard. Click an empty place on it first. Your system or another program may also have taken the keys. Give the command [others](settings.md#change-a-shortcut).

## A check is wrong

First read what it means in [Every finding explained](findings.md). NexMap knows only what you drew. If the finding is still wrong, please tell us with a small example.

## Labels do not line up

Print at 100%, not "fit to page". Then see [Use a sheet that is part used](rack-labels.md#use-a-sheet-that-is-part-used) to move the print.

## NexMap could not look for a new version

- Are you connected? Can your browser open GitHub?
- Is your computer's clock right? A wrong date breaks secure connections.
- At work, a firewall may block it. Get the new version from the [download page](https://github.com/NetBlueprints/nexmap/releases/latest).

## NexMap closed by itself

Open it again. Your work is [put back](saving.md#unsaved-work-is-kept). At the library, NexMap offers **See the report**. Please send it: you see all of it first.
