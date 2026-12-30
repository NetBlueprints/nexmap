# Accessibility

NexMap can be used without a mouse, with a screen reader, and with larger text and less motion. On a Mac, press <kbd>Cmd</kbd> where this page says <kbd>Ctrl</kbd>, and <kbd>Option</kbd> for <kbd>Alt</kbd>.

## Use the keyboard alone

### Get around the window

| Keys | What they do |
| --- | --- |
| <kbd>F6</kbd> and <kbd>Shift</kbd>+<kbd>F6</kbd> | Go to the next or the previous part of the window: drawing, inspector, panel, library |
| <kbd>Tab</kbd> and <kbd>Shift</kbd>+<kbd>Tab</kbd> | Go through what is in that part |
| <kbd>Ctrl</kbd>+<kbd>K</kbd> | Run any command by name |
| <kbd>Esc</kbd> | Close what is open, or step back |

A ring shows where the keyboard is.

### Work on the drawing

1. Press <kbd>Tab</kbd> on the drawing to go from device to device, in reading order. After the last one, the key goes on to the next part of the window, so you are never caught.
2. <kbd>Enter</kbd> selects the device you are on, or lets go of it. You can select several this way.
3. The arrow keys move what is selected, and with <kbd>Shift</kbd> further.
4. <kbd>Shift</kbd>+<kbd>F10</kbd>, or the Menu key, opens the menu for it.
5. <kbd>A</kbd> adds a device by name.

To join devices without a mouse, select them, open the menu and choose **Join into one network** or **Join to the hub**. Or [write the links as text](nextext.md): `SW-1 - PC-1`.

### Work in the racks

<kbd>Left</kbd> and <kbd>Right</kbd> go from rack to rack, and <kbd>Up</kbd> and <kbd>Down</kbd> from device to device. <kbd>Alt</kbd> with up or down moves gear. When you have picked gear from the library, the arrow keys go from one free slot to the next, and <kbd>Enter</kbd> puts it in. <kbd>P</kbd> connects ports from lists, so that you need not aim at small sockets.

### Work on a floor

In [Whereabouts](whereabouts.md), <kbd>Ctrl</kbd>+<kbd>F</kbd> goes to what is not placed yet. <kbd>Enter</kbd> takes a thing up, the arrow keys move it, and <kbd>Enter</kbd> puts it down. To draw a room (<kbd>R</kbd>), to set the scale or to measure (<kbd>M</kbd>), the arrow keys move a cross and <kbd>Enter</kbd> sets a point. A screen reader hears how far it is from the edges, and in which room. <kbd>Tab</kbd> and <kbd>Enter</kbd> choose several, as on the drawing, and <kbd>Ctrl</kbd>+<kbd>A</kbd> all on the floor or in the chosen room.

### Work in the library

Arrow keys go from project to project. <kbd>Enter</kbd> opens one, and <kbd>Space</kbd> shows its details. <kbd>Shift</kbd> with the arrows selects several.

[Every command and its keys](shortcuts.md) has the rest. You can [change any of them](settings.md#change-a-shortcut).

## Use a screen reader

Buttons, fields, lists and dialogs have names that a screen reader can say. On the drawing, the device you are on is read out with its type, address and number of links, and whether it is selected or breaks a rule.

**Topology outline** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>O</kbd>) is the best way to read a design. It has every device with what it is joined to, then the subnets, VLANs and racks, as a list. You can copy it as plain text. See [Read the whole design as text](tables.md#read-the-whole-design-as-text).

The tables under the drawing hold the same facts, and [NexText](nextext.md) lets you write a design without seeing it.

> [!NOTE]
> How well this works depends on your system and screen reader. If something is not read out, or is read out wrongly, please [tell us](help.md#report-a-problem). Say which screen reader you use.

## See it better

- **Text size** goes up to Larger, and changes the words around the drawing. **Name size** changes the names on it.
- Zoom the drawing as far as you like, up to 800%.
- Choose **Light** or **Dark**, whichever you read better, and a stronger or fainter **Grid**.

Nothing is said by colour alone. States have a word and a mark. When a drawing is coloured by VLAN, lines differ in pattern too, and the legend can pick out one group at a time.

## Less motion and sound

- **Motion** follows your system. If your computer asks apps to reduce motion, NexMap only fades things, and nothing changes its place on the way. You can choose that in NexMap alone with **Subtle**.
- With **Off** nothing fades, moves or blinks at all. **Turn motion on or off** in [Search and commands](network-designer.md#search-for-anything) does it from the keyboard. [Settings](settings.md#sound-and-motion) has the difference between the choices.
- Nothing is said by motion alone, and you never have to wait for it: keys and clicks count while something is still moving.
- **Sounds** can be turned off. No sound tells you anything that is not on the screen too.
- The opening needs no input, and any of <kbd>Enter</kbd>, <kbd>Space</kbd> and <kbd>Esc</kbd> goes past it. With less motion it is a still picture.
- [Tours](help.md#take-the-tour) work without a mouse: <kbd>Alt</kbd>+<kbd>Enter</kbd> goes on, **Show me** does what a step asks for, and <kbd>Esc</kbd> ends it.

These are all in [Settings](settings.md).
