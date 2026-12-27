# The project library

The library is the first screen. It holds every project, with folders, tags, tasks and search. On a Mac, press <kbd>Cmd</kbd> where this page says <kbd>Ctrl</kbd>, and <kbd>Option</kbd> for <kbd>Alt</kbd>. **Go to the project library**, or the arrow at the top left of a project, brings you here.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/library-dark.webp"><img src="images/library-light.webp" alt="The library's overview: what to do next, what needs attention, some figures, and recent projects"></picture>

## Start something

**New project** asks [what you would like to make](getting-started.md#start-a-project): a network diagram, a rack design or both together. An empty library offers the first two at once. **Open a file** brings in a project you have.

## Overview

**Next up** lists what is waiting for you: work that was not saved, files that are missing, and tasks that are due. Each has a button to deal with it. Below are figures about all your projects, the ones you opened last, and what has happened lately.

**Open issues** counts what [Checks](checking-your-design.md) finds in your designs, as they were last saved. It leaves out notes, which are often fine as they are. NexMap counts in the background, so just after an update it can say **Not known yet** for a moment. A [protected](passwords.md) project stays **Not known**: nothing about its design is kept outside its file.

## All projects

**All projects** shows them in one of three ways:

| Layout | Command | Key |
| --- | --- | --- |
| Covers | **Projects as cards** | <kbd>Alt</kbd>+<kbd>1</kbd> |
| Table | **Projects as a table** | <kbd>Alt</kbd>+<kbd>2</kbd> |
| Board | **Projects by status** | <kbd>Alt</kbd>+<kbd>3</kbd> |

<picture><source media="(prefers-color-scheme: dark)" srcset="images/board-dark.webp"><img src="images/board-light.webp" alt="Projects on a board with a column for each status"></picture>

Double-click a project to open it. Click it once to choose it. With several chosen, a bar below does the same to all of them. Right-click for everything you can do: open, pin, rename, duplicate, or move it to the trash. **Show the file** opens its folder.

Pinned projects come first.

The picture on a project is its diagram, or its racks if that is all it has. Below its name is how much it holds, such as `12 devices` or `3 racks, 41 units used`.

### Find the ones you mean

- Type in **Filter by name or client**.
- **Kind** shows **Network diagrams**, **Rack designs** or those with **Both together**.
- **Status**, **Tag** and **Needs** narrow the list. **Needs** has **Open issues**, **Overdue**, **Unsaved work** and **File missing**.
- The order can be **Last opened**, **Name**, **Last changed**, **Due date** or **Status**.

## Folders, tags and status

**Folders** sort projects in the library, and can hold other folders. Files on your disk do not move. Drag a project onto a folder, or use **Move to** in its menu. Removing a folder moves what was in it up a level.

**Tags** mark what projects share, such as Fibre or Client site. A project can have many. Each tag has one of eight colours.

**Status** says how far a project is: **Idea**, **Designing**, **In review**, **Building**, **Live** or **Archived**. On the board, drag a project to another column to change it.

## A project's details

Choose **Details**, or press <kbd>Space</kbd>.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/drawer-dark.webp"><img src="images/drawer-light.webp" alt="The details of a project: a picture, figures, status, due date, client, folder, logo, tags and notes"></picture>

- **About** has the status, due date, client or site, folder, [logo](logo.md), tags, notes and milestones.
- **Tasks** are explained in [Tasks and milestones](tasks.md).
- **Versions** has [earlier versions](versions.md) to bring back.
- **Activity** lists what happened to the project.

For a [protected](passwords.md) project, open it first to see these.

## Search everything

**Search the library** (<kbd>Ctrl</kbd>+<kbd>K</kbd> or <kbd>/</kbd>) looks in every project at once: names, notes, tags, tasks, devices, racks and subnets. Type the start of a word, an address or a serial number, such as `10.20.` or `FDO21`. Choose a device, and its project opens with the device selected.

Protected projects are found by the name of their file only. The trash is left out.

## The library folder

Projects are ordinary `.nexmap` files, usually in a folder called NexMap in your Documents.

- Put a `.nexmap` file in that folder, and it appears here.
- **Open a file**, a double-click on a file, or dropping it on the window adds a file from anywhere. It stays where it is.
- Move or rename files as you like. NexMap knows a project by what is in it, and finds it again in the library folder. If not, choose **Find it**.
- **Look for files again** (<kbd>F5</kbd>) reads the folder now.

### Two files of one project

If you open a copy of a project you already have, such as one a colleague sent back, NexMap asks which of the two you mean:

- **Open the one I have** opens the project in your library. Work you have not saved is still in it.
- **Open this as its own project** opens the copy. It becomes a project of its own, named after its file, and you can work on both.

<kbd>Esc</kbd> opens neither. A copy that NexMap finds in the library folder is listed under **Next up**, where **Make it separate** makes it a project of its own and opens it. To see how the two differ, use [Compare with a file](versions.md).

To use another folder, see [You and your library](settings.md#you-and-your-library).

## The trash

**Move to the trash** takes a project out of the lists. Its file is not touched. Under **Trash**, **Restore** brings it back. **Delete for good** deletes the file, with the project's tasks, notes and versions. **Empty the trash** does so for all. NexMap lists the files first, and this cannot be undone.

## Undo in the library

**Undo the last change** is <kbd>Ctrl</kbd>+<kbd>Z</kbd>, and **Redo the last change** is <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd>. They work for moving, tagging, renaming, tasks and the trash. Deleting for good cannot be undone.
