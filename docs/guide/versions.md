# Versions

NexMap keeps earlier versions of every project. You can look at one, compare it with what you have now, and bring it back.

## See earlier versions

Choose **Version history** in the menu with three dots at the top.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/history-dark.webp"><img src="images/history-light.webp" alt="The version history: a list of versions on the left, and on the right a picture of the chosen one and what restoring it would change"></picture>

Click a version. You see the design as it was, and under **If you restore it** what would come back, change or go.

| Button | What it does |
| --- | --- |
| **Restore** | Puts this version in place. Your present design becomes a version first, and **Undo** takes it back. |
| **Compare** | Shows what has changed since: on the diagram, or in a list beside the racks then and now if the design is only racks. |
| **Save as a file** | Writes the version to a `.nexmap` file, as a project of its own. |
| **Delete** | Deletes this version for good. Your design stays as it is. |

The library shows the same list in a project's details, under **Versions**.

## Keep a version yourself

In the version history, type a name under **Keep the design as it is now**, such as *Agreed with the client*, and choose **Save a version**. A version with a name stays until you delete it. A project can have 100 of them.

To keep one that NexMap made, click the pencil beside its name and give it a name.

## When NexMap keeps one

| Its name | When |
| --- | --- |
| Saved version | You named it |
| While editing | Every ten minutes as you work |
| When opened | The file as it was, before your first save after opening it |
| Before an import | You import something |
| Before applying NexText | You apply text |
| Before adding a template | You add a ready-made design |
| Before automatic fixes | You let NexMap fix problems or rules |
| Before a restore | You bring back a version |
| Before replacing changes on disk | You saved over a file that something else had changed |

Automatic versions thin out as they age. All of the last day stay, then one an hour for a week, then one a day. At most 50 are kept.

> [!NOTE]
> Versions are on this computer, in the app's own folder. They are not in the `.nexmap` file, so they do not travel with it. [Backups](saving.md#make-backups) says how to keep them safe.

## Compare two versions

For a design that is only racks, choose **Compare** or **Compare with a file** in the version history. Click a line of the list to go to what has changed.

In the diagram, open **Compare** below the drawing, or run **Compare versions**. At first it compares your design with how it was when you opened it.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/compare-dark.webp"><img src="images/compare-light.webp" alt="The Compare panel: devices that were added, removed and changed, with the old and new values, and rings round them on the drawing"></picture>

What was added or changed gets a ring on the drawing. The list says what each change was. Click a line to go there. The list grows as you work.

- **Choose a version** compares with an earlier one.
- **Compare from here on** starts afresh from this moment.
- **Copy as a change log** puts the list on the clipboard, ready for a message or a ticket. If a price has changed, it is left out unless you tick **With prices**.

## Compare with a file

A colleague sent you their copy? Choose **Compare with a file** in the version history. NexMap only reads the file, and does not add it to your library. The list shows how your design differs from theirs.

Things are matched by what they are inside the file, not by name. So this works for copies of the same project. Two designs that were drawn apart share nothing, and everything shows as added or removed.

## Undo or a version?

**Undo** goes back step by step, up to 500 steps, until you close the project. A version survives closing, and goes back in one go. Use undo for what you did just now, and versions for what you did last week.
