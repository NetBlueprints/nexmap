# Saving and recovery

Your designs are files on your own computer. NexMap looks after unsaved work, and keeps earlier versions. On a Mac, press <kbd>Cmd</kbd> where this page says <kbd>Ctrl</kbd>.

## Save

**Save** (<kbd>Ctrl</kbd>+<kbd>S</kbd>) writes the design to its file. The bottom left of the diagram says how things stand:

| Words | Meaning |
| --- | --- |
| **Saved** | The file has everything. |
| **Nothing to save yet** | The project is new, and nothing is in it. |
| **Not saved yet** | There are changes that are not in the file. NexMap keeps them safe meanwhile. |
| **Saving** | It is being written. |
| **Not saved** | It did not work. A message says why. |
| **The file has changed** | Something else changed the file: see [below](#the-file-has-changed). |
| **Not in a file** | The design has no file yet. **Save** asks where to put it. |

A new project has a file from the start, in your library folder.

NexMap writes the whole new file beside the old one, and then swaps them in one step. If the power fails, you have the old file or the new one, never half of each.

## Unsaved work is kept

You need not save before you close NexMap or go back to the library. **Quit** (<kbd>Ctrl</kbd>+<kbd>Q</kbd>) and closing the window do the same: they wait until your work is stored. A second after your last change, and at least every ten seconds while you work, NexMap stores what you have in its own folder.

If NexMap or the computer stops, open the project again. Your work is put back, and a message says so. **Undo** returns to the file as you last saved it. The library's overview lists such projects under [**Next up**](library.md#next-up), with **Recover**. To do without the work, right-click the project and choose **Throw away unsaved work**.

If the file was changed elsewhere in the meantime, NexMap does not put your work over it. You find it among the project's [versions](versions.md), as *Unsaved work*.

## The file has changed

This can happen if the file is in a folder that several computers share, or if you copied another over it. NexMap does not write over what it has not seen. Choose:

- **Save mine, keep the other in history**: your design goes into the file. The other becomes a [version](versions.md), so nothing is lost.
- Close the message, and open the project again later to use the other one. Your work stays among the versions.

> [!TIP]
> To work on one project with others, take turns. If two of you changed it, use [Compare with a file](versions.md#compare-with-a-file) to see the differences.

Only one window can change a project at a time. That holds on one computer. It cannot see who has the file open on another.

## Make backups

NexMap keeps versions, but on the same disk as your projects. A backup belongs somewhere else.

1. Close NexMap, so that everything is written.
2. Copy the library folder. It has the designs.
3. Copy the app's own folder too, if you want the tasks, tags, folders, versions and settings.

To bring back a design, put its `.nexmap` file in the library folder. NexMap finds it by itself. To bring back everything, close NexMap and put both folders back.

If the project list is damaged, NexMap makes a new one from the files in your library folder, and keeps the damaged one. Designs are safe, as they do not depend on it.

## Several windows

Open NexMap again on Windows or Linux, and you get a second window, a little to the right and below the first. Both show the same library. A project can be open in one of them at a time.

## Where everything is kept

| | Projects | The app's own folder |
| --- | --- | --- |
| Linux | `Documents/NexMap` | `~/.local/share/nexmap` |
| Flatpak | `Documents/NexMap` | `~/.var/app/xyz.nexmap.NexMap/data/nexmap` |
| Mac | `Documents/NexMap` | `~/Library/Application Support/nexmap` |
| Windows, with the installer | `Documents\NexMap` | `%APPDATA%\nexmap` |
| Windows, from the Microsoft Store | `Documents\NexMap` | `%USERPROFILE%\.nexmap` |

On Windows, once you have opened a NexMap from the Microsoft Store, one from the installer uses `%USERPROFILE%\.nexmap` as well, so that both show the same. What was in `%APPDATA%\nexmap` stays there as it was. Copy both when you make a backup.

Choose another folder for projects under [You and your library](settings.md#you-and-your-library).

The app's own folder holds the project list, tasks, tags, versions, unsaved work and settings in one database, `catalogue.sqlite`, and downloads of new versions. Do not edit it by hand, and do not let a cloud service sync it while NexMap runs.

> [!WARNING]
> Putting the library folder in a synced folder is fine for one person. Wait for the sync to finish before you open the project on another computer.
