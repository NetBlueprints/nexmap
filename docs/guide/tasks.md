# Tasks and milestones

Write down what is left to do, with each project. NexMap gathers the tasks of all projects in one list and brings up what is due.

## Add a task

1. In the library, open a project's **Details** and choose **Tasks**.
2. Type in **Add a task**, and press <kbd>Enter</kbd>.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/taskdrawer-dark.webp"><img src="images/taskdrawer-light.webp" alt="The tasks of one project: some done, one started, with dates and priorities"></picture>

| To | Do this |
| --- | --- |
| Mark it done | Click the circle in front of it |
| Rename it | Click its name |
| Give it a date | Choose **Date** at the end of its line. **Today**, **Tomorrow**, **Next Monday** and others are ready to pick, and there is a calendar. |
| Change its order | Drag it, or press <kbd>Alt</kbd>+<kbd>Up</kbd> or <kbd>Alt</kbd>+<kbd>Down</kbd> (<kbd>Option</kbd> on a Mac) |
| Set its priority | In its menu: **Low**, **Normal**, **High** or **Urgent** |
| Say that you are on it | **Started** in its menu |
| Remove it | **Remove the task** in its menu |

## Make a task of what NexMap finds

Every finding can become a task: in **Checks**, **Health** and **Rules** below the drawing, and among the suggestions in the rack designer. So can every line of [What helps most?](health-and-tests.md#what-helps-most) Choose **Make a task** beside it. That is all. The task says what to do, such as *Give ACC-1 and ACC-2 different addresses*, and what was found stands below it. Rename it if you like.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/checks-dark.webp"><img src="images/checks-light.webp" alt="The Checks panel. Two findings say In your tasks, the others offer Make a task. The tasks are in the inspector, and the devices they are about have a dot"></picture>

A few words at the top right of the drawing offer **Undo** and **Show**, for all the tasks you made in one go. The button then says **In your tasks**, and leads to the task.

**For several alike**, right-click a finding and choose **One task for all 6 like this**. *Connect 6 devices* counts down as you go: *4 of 6 left*. On the keyboard, <kbd>Shift</kbd>+<kbd>F10</kbd> opens that menu for the chosen line.

### NexMap ticks it for you

An eye beside a task says that NexMap watches it. Put the design right, and the task is done by itself: *Done in the design, today at 14:20*. There is nothing to go back and tick.

- **It waits for two seconds without a change**, or until you save. What is only half done does not count, and nor does a pause while you hold something or have a menu open.
- **If the fault comes back**, for example because you undo the change, the task opens again and NexMap says so once.
- **You have the last word.** A task that you tick stays ticked, also while the fault is there. One that you open again stays open, until the fault has come and gone once more.
- **If you delete the device**, NexMap does not guess. The task asks: *The device is gone. Is this still to do?* Choose **Done** or **Keep**. A rule that you switch off, or that matches no device any more, asks the same.
- Tasks about racks are looked at once you have opened the racks.
- **A task from What helps most?** is done when what it promises is so, and not only when you did what it says. *Add a second link from ACC-2 to CORE-2* is done as soon as ACC-2 keeps the internet when CORE-1 fails.

NexMap looks only at the project that is open. In the library you see how far each task was then. Rest the pointer on the eye to see when NexMap looked last.

[<picture><source media="(prefers-color-scheme: dark)" srcset="images/film-tasks-that-finish-themselves-dark.webp"><img src="images/film-tasks-that-finish-themselves-light.webp" alt="Film, no sound: a task is made of an address that two devices share. The address is put right, and the task is ticked by itself"></picture>](https://nexmap.xyz/docs/desktop/tasks/#film-tasks-that-finish-themselves)

### See them in the design

- A device with open tasks has a small dot at its lower right corner. Turn the dots off with **Dots on devices with tasks**, under **Views** at the top.
- Choose a device, and the inspector lists its tasks, each with a tick. With nothing chosen, it lists those of the whole project. In the rack designer that list is under **Suggestions**.

## Add a task about a device

In a drawing, right-click a device and choose **Add a task**. By name, it is **Add a task about this device** in the list of commands (<kbd>Ctrl</kbd>+<kbd>K</kbd>, or <kbd>Cmd</kbd>+<kbd>K</kbd> on a Mac). The design has to be saved as a project first.

If what you type is certainly about something NexMap has found on that device, such as *Give it another address*, the dialog offers **Watch this for me**. Tick it, and the task is ticked when that is put right.

The task goes with the project's others, and shows the device's name. **Show it in the design** beside it opens the project with the device selected. If you delete the device, the task stays, and NexMap says that the device is no longer in the design.

## See every task

Choose **Tasks** on the left of the library, or press <kbd>Ctrl</kbd>+<kbd>3</kbd> (<kbd>Cmd</kbd>+<kbd>3</kbd> on a Mac).

<picture><source media="(prefers-color-scheme: dark)" srcset="images/tasks-dark.webp"><img src="images/tasks-light.webp" alt="Every open task of every project, under headings for overdue, today, tomorrow and later"></picture>

Tasks stand under when they are due: **Overdue**, **Today**, **Tomorrow**, **Next seven days**, **Later** and **No date**. More urgent ones come first. Click a task to open its project's details. The button at the top shows or hides finished tasks.

The few that matter most now are under [**Next up**](library.md#next-up) in the overview, with the reason. You can tick them there.

## Milestones

Milestones are the few dates that matter for a project, such as *Design agreed* or *Cutover*. Find them under **About** in a project's details, below the notes.

1. Type in **Add a milestone**, and press <kbd>Enter</kbd>.
2. Choose **Set a date**.
3. Click its mark when it is reached.

They show as stops along a line, so you see at a glance how far you are. Within 30 days of one, [**Next up**](library.md#next-up) brings up what is still open in the project.

A project has a due date of its own too, under **Due**. A project past that date counts as overdue, unless its status is **Live** or **Archived**.

## Good to know

- Tasks belong to the library on this computer. They are not in the `.nexmap` file. If you send someone the file, your tasks stay with you.
- NexMap 0.5.0 can share the library with this version. It shows these tasks like any other and keeps what NexMap watches, but only this version ticks them.
- A project can have up to 10,000 tasks.
- The tasks of a [protected](passwords.md) project are encrypted, like the rest of it. They do not show in the list of all tasks until you open the project.
- NexMap has no reminders that pop up. It shows what is due when you open the library.
