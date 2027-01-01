# Select, align and tidy

On a Mac, press <kbd>Cmd</kbd> where this page says <kbd>Ctrl</kbd>, and <kbd>Option</kbd> for <kbd>Alt</kbd>.

## Select things

| To select | Do this |
| --- | --- |
| One thing | Click it |
| One more, or one less | <kbd>Shift</kbd> or <kbd>Ctrl</kbd> and click |
| Everything in an area | Drag a box from an empty place |
| An odd shape | Press <kbd>Q</kbd> and draw round it |
| **Select everything** | <kbd>Ctrl</kbd>+<kbd>A</kbd> |
| Nothing | <kbd>Esc</kbd>, or click an empty place |

A box takes the devices and notes it touches, and zones that are wholly inside it. It takes links only if it holds nothing else.

A small bar appears beside what you selected, with the commands you need most. Right-click for all of them.

## Move things

Drag them. Links follow. As you drag, edges catch on those of nearby devices, and thin lines show what lines up. Hold <kbd>Alt</kbd> to place something freely.

Arrow keys move what is selected a little, and with <kbd>Shift</kbd> further. **Snap to grid**, in the **More** menu (three dots) and in [Settings](settings.md#canvas), makes everything land on a grid. <kbd>Esc</kbd> during a drag puts everything back.

## Line things up

Select two or more things. In the inspector, the bar beside them or the right-click menu, choose:

- **Align left**, **Align centre** or **Align right**, to line them up in a column.
- **Align top**, **Align middle** or **Align bottom**, to line them up in a row.
- With three or more, **Space out across** or **Space out down**. The buttons call these **Space evenly across** and **Space evenly down**. The outer two stay where they are.

## Let NexMap do it

| Command | What it does |
| --- | --- |
| **Tidy up** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>L</kbd>) | Straightens what you have, moving things as little as it can, and takes links round the devices they run behind. Then it shows the whole drawing. If links still cross a lot, it says so: **Arrange in rows** helps there. With several things selected, it tidies only those. |
| **Tidy by site** | [Puts each site by itself](#tidy-a-large-network-by-site), with the links between them in the room between. |
| **Arrange in rows** | Lays the whole drawing out afresh, with the way in on top and a row for each step away from it. |
| **Route links round devices** | [Bends links](connections.md#keep-links-clear-of-devices) that run behind devices. |

Each is one step, so <kbd>Ctrl</kbd>+<kbd>Z</kbd> puts everything back.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/several-dark.webp"><img src="images/several-light.webp" alt="Six devices selected, with the bar beside them and the buttons to line them up in the inspector"></picture>

## Tidy a large network by site

In a network with many sites, one shared line to the provider ties everything together, and the sites end up mixed. **Tidy by site** keeps each one together.

1. Say where your devices are: see [Places](places.md#put-things-in-a-place). A device in a rack is where its rack is.
2. Choose **Tidy by site** in the **More** menu, or right-click an empty part of the drawing.
3. If you have buildings, floors or rooms, choose under **Keep together** what to go by.
4. Leave **Draw a zone round each site** on if you want each to have a frame with its name.
5. Choose **Tidy by site**.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/sitestidy-dark.webp"><img src="images/sitestidy-light.webp" alt="Ten sites, each in a zone with its name, and the links between them running in the room between"></picture>

- **A site that stands by itself already keeps its arrangement.** It moves as a whole, with its notes, zones and bends. Only a site that is mixed up with others is laid out afresh. So doing it again after a small change moves little.
- **What is locked stays**, and the rest goes round it.
- Links from one site to another go round the others. Bends you made in those by hand are lost. Links within a site keep theirs.
- Devices without a place stand together. If they are all providers, they stand at the top.
- A zone that holds devices of several sites stays as it is. NexMap says so.
- The zones it draws are ordinary zones. Tidying again fits them to what is in the site.

One <kbd>Ctrl</kbd>+<kbd>Z</kbd> takes all of it back. In a very large design it can take a moment, and **Cancel** stops it. To look at one site at a time without moving anything, see [Overview of sites](views-and-colours.md#see-the-sites-as-cards).

## Group and lock

**Group** (<kbd>Ctrl</kbd>+<kbd>G</kbd>) keeps devices, notes and zones together: click one, and all are selected. **Ungroup** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>G</kbd>) undoes that.

**Lock or unlock** fixes things in place. What is locked cannot be moved or deleted by accident, and [NexText](nextext.md) leaves it alone.

**Bring to front** (<kbd>Ctrl</kbd>+<kbd>]</kbd>) and **Send to back** (<kbd>Ctrl</kbd>+<kbd>[</kbd>) decide what covers what on the same layer.

## Layers

A layer is a part of the drawing that you can hide or lock by itself, such as Wired and Wi-Fi. They are at the bottom of the library, and the one on top of the drawing is at the top of the list.

| To | Do this |
| --- | --- |
| Add one | Choose the plus beside **Layers** |
| Rename it | Click its name and type |
| Hide or show it | Click the eye |
| Lock it | Click the padlock |
| Put things on it | Select them. Then choose the layer under **Layer** in the inspector, or **Move the selection here** in the layer's menu |
| Change the order | **Move up** or **Move down** in its menu |
| Take it away | **Remove, and keep what is on it**. What was on it goes to another layer |

New things go on the first layer that is shown and not locked. A design always has at least one.

> [!NOTE]
> Hiding a layer only hides it from the drawing. Its devices are still checked, listed and exported in tables. Saved [views](views-and-colours.md#keep-a-view) remember which layers show.

## Undo

**Undo** is <kbd>Ctrl</kbd>+<kbd>Z</kbd>. **Redo** is <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd> or <kbd>Ctrl</kbd>+<kbd>Y</kbd>. Everything you change in a design can be undone, up to 500 steps, also after you save. For anything older, see [Versions](versions.md). What comes back fades in at its place, and what was moved glides back, so you see what **Undo** did. A line says it too, such as "Taken back: Connect ports", as it may be out of view. [Motion](settings.md#sound-and-motion) in the settings has less of that, or none.

Moving the view, zooming and colouring change nothing in the design, so there is nothing to undo.
