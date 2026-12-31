# The project library

The library is the first screen. It holds every project, with folders, tags, tasks and search. On a Mac, press <kbd>Cmd</kbd> where this page says <kbd>Ctrl</kbd>, and <kbd>Option</kbd> for <kbd>Alt</kbd>. **Go to the project library**, or the arrow at the top left of a project, brings you here.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/library-dark.webp"><img src="images/library-light.webp" alt="The library's overview: what to do next, what needs attention, some figures, and recent projects"></picture>

## Start something

**New project** asks [what you would like to make](getting-started.md#start-a-project): a network diagram, a rack design or both together. An empty library offers the first two at once. **Open a file** brings in a project you have.

## Overview

The overview begins with [what is next](#next-up). Below are figures about all your projects, the ones you opened last, and what has happened lately.

**Overdue** counts tasks, milestones and projects whose date has passed.

**Open issues** counts what [Checks](checking-your-design.md) finds in your designs, as they were last saved. It leaves out notes, which are often fine as they are. NexMap counts in the background, so just after an update it can say **Not known yet** for a moment. A [protected](passwords.md) project stays **Not known**: nothing about its design is kept outside its file.

## Next up

**Next up** answers *what now?* It has at most five lines, the most pressing first. Each says what to do, why, and has one button that does it or takes you there. A task or a milestone also has a circle in front, to tick it on the spot.

- *Recover Harbour office. Work from Friday was not saved.*
- *Give ACC-1 and ACC-2 different addresses. Harbour office is due on Tuesday.*
- *Renew the warranties of FW-1 and UPS-A. Harbour office. They end on 14 Jan.*
- *Set a date for Depot. 6 of 7 tasks are done.*

<picture><source media="(prefers-color-scheme: dark)" srcset="images/next-dark.webp"><img src="images/next-light.webp" alt="Next up with five lines: unsaved work to recover, a task for today, two devices that share an address in a project that is due, warranties that end, and a project that needs a date"></picture>

**Not now** puts a line away until tomorrow. The list moves on at midnight, also in a window you leave open. A line is back sooner if something about it changes, such as its date. **Undo** takes that back, and **Bring back** below the list does so for all you put away today.

When nothing is waiting, it says so, and offers the project you had open last.

Right-click a line for everything you can do with its project. A project's [details](#a-projects-details) have the same for that project alone, under **Next**.

### In what order

The order is always this one. There is no score behind it.

| | What | First among these |
| --- | --- | --- |
| 1 | **Work that could be lost**: unsaved work, and files that are not where they were | Unsaved work |
| 2 | **Now**: tasks, milestones and projects that are due today or were due before, and tasks marked **Urgent** without a date | The more urgent, then the earlier date |
| 3 | **What a date is waiting for**: tasks that are due within a week, and what is open in a project with a milestone or due date within 30 days. That is what [Checks](checking-your-design.md) found to be wrong, parts missing between two ports, and tasks | The nearest date, then the more urgent |
| 4 | **Left alone for more than a week**: tasks you have **Started**, and projects with open tasks that are designed, reviewed or built. One at a time | Tasks |
| 5 | **Warranties** that end within 30 days, from **Warranty ends** on a device | The nearest date |
| 6 | **Loose ends**: a task that asks if it is still to do, a high priority without a date, a project whose tasks are all done, a copy of a project, a project that needs a date, a mistake in a project without one. One at a time | In this order |

What is still equal goes by the project you opened last. One project has two lines at most while others have something too. Projects that are **Archived** come up only for work that could be lost, and the dates of a project that is **Live** no longer count.

### What it goes by

NexMap opens no file for this. It uses what the library knows from when each project was saved last. Of a [protected](passwords.md) project only unsaved work, a missing file and a due date come up, until you open it.

## All projects

**All projects** shows them in one of three ways:

| Layout | Command | Key |
| --- | --- | --- |
| Covers | **Projects as cards** | <kbd>Alt</kbd>+<kbd>1</kbd> |
| Table | **Projects as a table** | <kbd>Alt</kbd>+<kbd>2</kbd> |
| Board | **Projects by status** | <kbd>Alt</kbd>+<kbd>3</kbd> |

<picture><source media="(prefers-color-scheme: dark)" srcset="images/board-dark.webp"><img src="images/board-light.webp" alt="Projects on a board with a column for each status"></picture>

Double-click a project to open it. Click it once to choose it, and it has a button **Open** too. With several chosen, a bar below does the same to all of them. Right-click for everything you can do: open, pin, rename, duplicate, or move it to the trash. **Show the file** opens its folder.

Pinned projects come first.

The picture on a project is its diagram, or its racks if that is all it has. Below its name is how much it holds, such as `12 devices` or `3 racks, 41 units used`.

### Find the ones you mean

- Type in **Filter by name or client**.
- **Kind** shows **Network diagrams**, **Rack designs**, those with **Both together**, **Lifelines**, which say [what runs](services.md) and nothing else, or **Whereabouts**, which are about [where things stand](whereabouts.md).
- **Status**, **Tag** and **Needs** narrow the list. **Needs** has **Open issues**, **Overdue**, **Unsaved work** and **File missing**. A project counts as overdue when its own date has passed, or that of a task or milestone in it.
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
