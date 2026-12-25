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
| **Tidy up** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>L</kbd>) | Straightens what you have, moving things as little as it can. With several things selected, it tidies only those. |
| **Arrange in rows** | Lays the whole drawing out afresh, with the way in on top and a row for each step away from it. |
| **Route links round devices** | [Bends links](connections.md#keep-links-clear-of-devices) that run behind devices. |

Each is one step, so <kbd>Ctrl</kbd>+<kbd>Z</kbd> puts everything back.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/several-dark.webp"><img src="images/several-light.webp" alt="Six devices selected, with the bar beside them and the buttons to line them up in the inspector"></picture>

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

**Undo** is <kbd>Ctrl</kbd>+<kbd>Z</kbd>. **Redo** is <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd> or <kbd>Ctrl</kbd>+<kbd>Y</kbd>. Everything you change in a design can be undone, up to 500 steps, also after you save. For anything older, see [Versions](versions.md).

Moving the view, zooming and colouring change nothing in the design, so there is nothing to undo.
