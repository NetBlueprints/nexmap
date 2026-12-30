# Settings

Open them with <kbd>Ctrl</kbd>+<kbd>,</kbd> (<kbd>Cmd</kbd>+<kbd>,</kbd> on a Mac), or with the button at the bottom left of the library. Every change counts at once, for all projects. Type in **Search settings** to find one.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/settings-dark.webp"><img src="images/settings-light.webp" alt="The settings window, open at Appearance: theme, accent, density and text size"></picture>

**Reset to defaults** puts the section you are looking at back as it was at first. Your name and library folder are not touched.

## Appearance

| Setting | Choices | What it does |
| --- | --- | --- |
| **Theme** | Light, Dark, System | System follows your computer. **Change between light and dark** is a command too. |
| **Accent** | Blue, Violet, Teal, Orange, Pink | The one live colour: what is chosen, and what is on the move. |
| **Density** | Comfortable, Compact | Compact fits more rows in tables and lists. |
| **Text size** | Small, Normal, Large, Larger | The words around your drawing. Zoom changes the drawing itself. |

## Canvas

| Setting | Choices | What it does |
| --- | --- | --- |
| **Grid** | Off, Faint, Normal, Strong | The dots behind a drawing. |
| **Snap to grid** | On, off | Things you drag land on the grid. Hold <kbd>Alt</kbd> while dragging to place freely. |
| **Name size** | Small, Normal, Large | The names under devices. |
| **Show addresses** | On, off | Under each device's name. |
| **Show link labels** | On, off | Names and speeds, where there is room. |
| **Show ports** | On, off | At the ends of links, when zoomed in close. |
| **New links run** | Straight, Right-angled, Curved | Links you already have stay as they are. |
| **Arrows on new links** | None, One end, Both ends | |
| **Map of the design** | On, off | In the corner, when part of the drawing is out of sight. |
| **Cable lengths** | Follow my system, Metres, Feet | What the racks, lists, labels and exports show, and what you type. The first goes by your computer's region. |
| **Colour new cables by kind** | On, off, and a colour for each kind | A new cable gets the colour of its [kind](rack-cabling.md#kinds-of-cable). Press a kind to choose its colour. Cables you have keep theirs. |
| **Show cables by kind** | On, off | Draws every cable in the racks in the colour of its kind, on the screen and in exports. The design does not change. |
| **Lifelines: what runs on the machines** | On, off | Offers [that side](services.md) in every project, for a new one, in the search, and in the tour of what's new. A project that has services always shows it. |
| **Whereabouts: where everything stands** | On, off | Offers [the floors](whereabouts.md) in every project and in the search. Turning it off deletes nothing: a project that has a floor plan always shows it. |

Resetting this section also forgets which [looks](devices.md#choose-a-look) you chose last.

## Mouse and touchpad

| Setting | Choices | What it does |
| --- | --- | --- |
| **Scrolling** | Moves the view, Zooms | Hold <kbd>Ctrl</kbd>, or <kbd>Cmd</kbd> on a Mac, for the other one. |
| **Zoom speed** | 25% to 300% | How far one turn of the wheel goes. |
| **Reverse zoom** | On, off | Scrolling up zooms out. |

If you use a mouse with a wheel, **Zooms** may suit you better. It is the same on the diagram and in Lifelines.

## Sound and motion

| Setting | Choices | What it does |
| --- | --- | --- |
| **Sounds** | On, off | Small sounds when things connect, land or fail. **Turn sound on or off** is a command too. |
| **Volume** | 0% to 100% | Let go of the slider to hear it. |
| **Sounds in the rooms** | On, off | A cat, a digger and the like, where a design is shown [as rooms](services.md#the-same-as-rooms). They are off when **Sounds** is. |
| **Motion** | Follow my system, Full, Subtle, Off | How much moves on its way. The small example beside it shows the difference: press it to see it again. **Turn motion on or off** is a command too. |

<picture><source media="(prefers-color-scheme: dark)" srcset="images/settingsmotion-dark.webp"><img src="images/settingsmotion-light.webp" alt="The Sound and motion section: Motion with a small example of two joined devices, and the choices Follow my system, Full, Subtle and Off"></picture>

Some of what you will see with **Full**:

- A device you add settles into its place, and one you delete fades. **Undo** and **Tidy up** let devices glide with their links. More than 300 at once are simply there.
- While you draw a link, a ring closes round the device it will join. A [path](health-and-tests.md) is followed from its start to its end.
- Gear sits down on its rails and its ears light up. Gear with no room shakes once, and the reason is there in words.
- The mark slides to the tab or the choice you take, ticks are drawn, and dialogs come from nearby. The word about a [task](tasks.md) comes and goes the same way, and the dots of its devices fade in and out.
- A figure that changes in front of you, such as **Soundness** or the power of a rack, counts to its new value.

Motion shows where something came from or went. It never makes you wait: what you do counts at once, also while something is still moving, and only the picture follows.

| Motion | What you see |
| --- | --- |
| **Follow my system** | **Full**, or **Subtle** if your computer asks apps to reduce motion. On a computer without a graphics card it is **Subtle** too. |
| **Full** | Things come from nearby and glide to a new place, in less than a third of a second. |
| **Subtle** | Only fades and colours. Nothing changes its place on the way, and the view jumps. |
| **Off** | Everything is simply there. Nothing fades, the text cursor does not blink, and where NexMap is busy it says so in words. |

## You and your library

| Setting | What it does |
| --- | --- |
| **Your name** | Shown on this computer, and on the blueprints, PDFs, documentation and install packets you export. It is never sent anywhere. Leave it empty if you like. |
| **Library folder** | New projects are saved here. **Choose...** picks another folder. No files are moved: projects in the old folder stay in your library, where they are. |
| **Settings file** | See the next part. |
| **The opening** | **Play it** shows the first-launch sequence again, with its sounds. It asks nothing, and your projects stay as they are. |

### Take your settings to another computer

- **Save settings to a file** writes them to `nexmap-settings.json`.
- **Read settings from a file** uses such a file. **Put back** returns to what you had.

Your name, the library folder, whether to look for new versions and which tours you have seen stay out of the file. They belong to one computer. Your shortcuts are in it.

## New versions

| Setting | What it does |
| --- | --- |
| **Look for new versions** | **Once a day** or **Only when I ask**. NexMap asks GitHub, which sees the request as any website does. Nothing about you or your designs is sent, and nothing is installed without you. |
| **This version** | The version you have, and a button to look now. |
| **What's new** | What each version brought. |

If your copy cannot update itself, such as a Flatpak, the reason stands here instead of the choice. See [Update or remove NexMap](update.md).

## Shortcuts

<picture><source media="(prefers-color-scheme: dark)" srcset="images/settingskeys-dark.webp"><img src="images/settingskeys-light.webp" alt="The Shortcuts section: every command with its keys and a button to change them"></picture>

This lists every command, with the keys it has. [Every command and its keys](shortcuts.md) shows them as they come.

### Change a shortcut

1. Find the command. Typing part of its name in the search is quickest.
2. Choose **Change**, and press the new keys. <kbd>Esc</kbd> calls it off.
3. If another command has those keys, NexMap says which. **Use it here** moves them, and leaves the other without keys.

**Put back** returns one command to its usual keys. **Reset to defaults** does so for all.

A letter by itself can be a shortcut. It works while the drawing has the keyboard, and never while you type in a field. <kbd>Esc</kbd>, <kbd>Enter</kbd> and <kbd>Tab</kbd> cannot be used by themselves.

A command can have one shortcut of your own. If it came with two, such as **Redo**, yours takes the place of both.
