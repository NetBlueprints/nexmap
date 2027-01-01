# Update or remove NexMap

NexMap can look for new versions and install them for you. It asks first, and never looks before you have said yes.

## Choose when NexMap looks

The first time you are in the library, NexMap asks **Look for new versions?** Choose **Once a day** or **Only when I ask**. Closing the question counts as the second. You can change it in **Settings**, under **New versions**.

To look now, run **Check for updates**. It is in **Settings**, in **Help** under **What's new**, and in the menu on a Mac. You can also press <kbd>Ctrl</kbd>+<kbd>K</kbd> (<kbd>Cmd</kbd>+<kbd>K</kbd> on a Mac) and type its name.

NexMap asks GitHub, where the app is published. GitHub sees the request as any website does. Nothing about you or your designs is sent. [Privacy](privacy.md) says more.

## Install a new version

<picture><source media="(prefers-color-scheme: dark)" srcset="images/updates-dark.webp"><img src="images/updates-light.webp" alt="The window about a new version, with what it brings and the buttons Later and Download"></picture>

When there is a new version, a few words appear in the title bar. Click them.

1. Read what is new.
2. Choose **Download**. You can go on working. **Stop** keeps what there is, for next time.
3. Choose **Install and reopen**. NexMap keeps all your work first. Then it closes, and opens again as the new version, with the project you had open. A protected one asks for its password.

NexMap checks every download against a signature before it uses it. If something is wrong with the file, nothing is installed.

| How you installed it | What happens |
| --- | --- |
| Microsoft Store | The Store brings new versions, often later than the download page. NexMap never looks and never asks. |
| Windows with the installer, AppImage, Mac | NexMap replaces itself. |
| `.deb`, `.rpm`, Arch package | Your system asks for your password, because it installs the package. If it cannot ask, or the password is wrong, NexMap shows a command to copy into a terminal, and **Try again**. |
| Flatpak, or a Linux whose own files cannot change | Get the new version from the download page. |
| Archive, or your own build | Get the new version from the download page. |

### On Linux, with a package

The question for your password says **NexMap wants to install its new version**. When you update from 0.4.0 or earlier, it names `/bin/sh` one last time and begins with **Install the new NexMap**. Some systems want the password of an administrator instead of yours.

What gets your permission can do one thing only: put a newer version in place that NexMap's authors have signed. It checks that by itself, whoever asks. If the question comes up when you have not chosen **Install and reopen**, close it.

- **Another program is installing software.** NexMap waits for it. After a minute it says so, and you can try again when the other one is done. On Fedora it goes on waiting, and installs then.
- **You updated NexMap in another way while it was open.** Choose **Install and reopen**, and it opens the version that is there now. An older version never takes the place of a newer one.
- **You typed the command yourself.** Close NexMap and open it again to have the new version.

### If another NexMap window is still open

Only the one in which you chose **Install and reopen** closes. Any other goes on as the old version and says so when you come back to it. Save your work there, close it and open NexMap again. Until then it writes over nothing that the new version has saved: it says that the file has changed, and you choose.

### From the Microsoft Store

The Store can be behind. New versions are sent there by hand, so they arrive later than on the [download page](https://github.com/NetBlueprints/nexmap/releases/latest), and some are skipped. Sorry about that. If enough people use the Store version and [ask for it](https://github.com/NetBlueprints/nexmap/issues), this may become automatic. If you want every version as soon as it is out, [change to the installer](#the-store-and-the-installer).

Once the Store has a new version, there is nothing to do. It installs it while NexMap is closed, unless you have turned that off in the Store's settings. To look at once, choose **Check for updates** in NexMap, then **Open the Microsoft Store**, and **Get updates** or **Check for updates** there.

### On Windows, with the installer

NexMap closes, and a small window shows how far the installer is. Other NexMap windows close too. Their unsaved work is kept, and is back when you open the project again. The installer says the same if you start it yourself while NexMap is open.

If NexMap was installed for everyone, Windows asks for an administrator first.

If the installer cannot finish, the version you had opens again and says so. The disk may be full, or NexMap may not change the folder it is in.

### On a Mac

If NexMap may not change the folder it is in, or you opened it from the disk image, it opens the new version in Finder. Drag NexMap onto **Applications** and replace the one there. macOS asks nothing about a version that NexMap has installed itself.

## If a new version does not open

Until a new version has shown its window once, NexMap counts its starts. If two in a row end without a window, the AppImage and the Mac app put the version before it back by themselves, and tell you so. Other kinds of install open a page with a link to the version before.

You can always go back by hand. Every version is on the [releases page](https://github.com/NetBlueprints/nexmap/releases). A file that a newer version saved may be refused by an older one: see [Files from other versions](files.md#files-from-other-versions).

## See what each version brought

The first time a new version opens, a window shows **What's new**, with the few things you will notice, or with all of them and a tab for what was fixed. The rest is under **All versions**. If you skipped versions, theirs are there too. It comes once. When there is a [tour](help.md#take-the-tour) of what is new, **Show me** starts it, on a small sample and not in your own designs.

To read it again, open **Help** and choose **What's new**. The newest version is at the top, and yours is marked.

## The Store and the installer

On Windows there are two ways to get the same app. Both use the same projects in your Documents, and the same list of projects, tasks, tags, versions, settings and unsaved work.

**To change from the installer to the Store**, first look at **Help**, **About** for the version you have, and at the version in the Store, which counts one higher in front. If the one in the Store is older, stay with the installer for now: an older NexMap may not be able to read your list of projects. Otherwise get NexMap from the Store and open it once. It brings everything along. If the other NexMap is open, it says so: close that, then choose **Retry**. After that, better remove the other one: with two, the Start menu and **Open with** show two entries that look the same.

**To change back**, install it from the download page and open it. Everything is there.

You can have both, and even have both open. A project can be changed in one window at a time, whichever NexMap it belongs to. Three things to know:

- Keep both up to date. The one from the Store can be behind, and then it is better to use only the one from the installer. When one of them has changed the form of the list, an older one cannot read it any more and asks you to update.
- A NexMap from the installer that is older than the one in the Store may know only its own list. What you do there is added to the common list the next time you open the newer one. Nothing goes the other way until you update it.
- If you deleted a task or a tag in one and it was still in the old list, it may come back once.

## Remove NexMap

| System | How |
| --- | --- |
| Windows | Close NexMap. Then **Settings**, **Apps**, **Installed apps**, the three dots beside NexMap, **Uninstall** |
| Mac | Drag NexMap from Applications to the Bin |
| Debian, Ubuntu | `sudo apt remove nexmap` |
| Fedora | `sudo dnf remove nexmap` |
| openSUSE | `sudo zypper remove nexmap` |
| Arch | `sudo pacman -R nexmap` |
| Flatpak | `flatpak uninstall xyz.nexmap.NexMap` |
| AppImage, archive | Delete the file |

Removing the app does not touch your projects, your unsaved work or your settings. The question on Windows says so too. That is so for NexMap from the Microsoft Store too, although Windows says there **This app and its related info will be uninstalled**: NexMap keeps nothing of yours where Windows clears up. If you have two, removing one leaves the other as it was.

To remove all of that too, delete the library folder and the app's own folder. [Where everything is kept](saving.md#where-everything-is-kept) says where they are. A Mac also keeps a small file of its own about the app, `~/Library/Preferences/xyz.nexmap.NexMap.plist`.

> [!WARNING]
> The library folder holds your designs. Deleting it cannot be undone from within NexMap.
