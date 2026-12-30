# See racks in 3D

Choose **3D** at the top of the rack designer, or press <kbd>3</kbd> for **See the racks in 3D**. It is the same rack, with the same gear and cables, and you can work in it. On a Mac, press <kbd>Cmd</kbd> where this page says <kbd>Ctrl</kbd>.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/room-dark.webp"><img src="images/room-light.webp" alt="Three racks in 3D, seen from the front right, with their cables running along the managers and up to a tray above"></picture>

## Look around

| To | With a mouse | With a touchpad | With keys |
| --- | --- | --- | --- |
| Turn and tilt | Drag beside the rack, or anywhere with the right button | Two fingers | <kbd>Ctrl</kbd> and the arrow keys |
| Slide | Hold <kbd>Space</kbd> and drag | <kbd>Shift</kbd> and two fingers | <kbd>Ctrl</kbd>+<kbd>Shift</kbd> and the arrow keys |
| Zoom | Wheel | Pinch | <kbd>Ctrl</kbd>+<kbd>=</kbd> and <kbd>Ctrl</kbd>+<kbd>-</kbd> |
| Show everything | The button at the bottom right | The same | <kbd>Ctrl</kbd>+<kbd>0</kbd> |

On Linux with X11, a touchpad counts as a wheel, so two fingers up and down zoom. Drag with the right button to turn.

The compass at the top right shows where you stand. Click a mark on it to go there, or use these:

| Command | Key |
| --- | --- |
| **3D from the corner** | <kbd>5</kbd> |
| **3D from the front** | <kbd>6</kbd> |
| **3D from the rear** | <kbd>7</kbd> |
| **3D from the left** | <kbd>8</kbd> |
| **3D from the right** | <kbd>9</kbd> |

[<picture><source media="(prefers-color-scheme: dark)" srcset="images/film-look-round-and-hand-over-dark.webp"><img src="images/film-look-round-and-hand-over-light.webp" alt="Film, no sound: a cabinet in 3D is turned round, and its drawing is saved as a PDF"></picture>](https://nexmap.xyz/docs/desktop/rack-3d/#film-look-round-and-hand-over)

## Open a cabinet

**Sides** and **Doors** under the compass put the panels on or take them off. The commands are **Side panels on or off** (<kbd>S</kbd>) and **Doors on or off** (<kbd>D</kbd>). They are off at first, so that you can see in. A panel or roof that would take about half of the picture or more fades away as you turn or zoom, as it would only fill the picture with grey. So do roofs, sides and bases that only fill it together, as at an upper corner. What you see all of stays, and so do the roofs of a row from above. The rest is back when you go farther off. Turn close by, and the camera backs off before a side, where there is only metal. Turn on to the front or the rear, and it is as near as before.

**Row** shows all the racks, and **One** only the one you are working on.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/near-dark.webp"><img src="images/near-light.webp" alt="A rack from close by in 3D: coloured cables come out of the patch panels in their plugs, lie side by side in the managers and go down to the switches"></picture>

Go close, and you see which cable goes into which port. Each ends in a plug of its [kind](rack-cabling.md#kinds-of-cable), and an empty jack shows on which side the latch goes.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/plugs-dark.webp"><img src="images/plugs-light.webp" alt="Switches from very close in 3D: blue, green, yellow and orange cables, each with a plug and its latch in a port, and the cables going through the rings of a manager"></picture>

[Rooms](rack-areas.md) stand side by side, with their names on the floor. Click the floor of one for its details. A rack on a wall hangs on it, and gear in a [vertical bracket](rack-areas.md#vertical-brackets) has its ports where they are in life: tilt the view to look down on those that face up. Seen from behind, walls are only outlines, so that they hide nothing.

## Work in it

Everything works as in the flat view:

- Click gear to see its details. Drag it to another slot. NexMap says where it went, with **Undo** beside it.
- Choose gear in the library, and the slots where it fits light up.
- Drag from port to port to cable. Click a port to follow its run, or press <kbd>K</kbd> for the [key of the cables](rack-cabling.md#the-key).
- Colours, names, cables and a failed feed show here too.

You work on the side you are looking at. Turn round to work on the rear.

Notes do not show in 3D. Choose **Single** to see them.

## If it is slow

While you move, NexMap leaves out the finest lines of the gear, and fills them in when you stop. Cables stay as they are. If turning is still not smooth:

- Choose **One** instead of **Row**.
- Turn cables off with <kbd>C</kbd>.
- Make the window smaller.

See also [NexMap is slow](troubleshooting.md#nexmap-is-slow). If your computer asks apps to reduce motion, or [Motion](settings.md#sound-and-motion) is **Subtle** or **Off**, the view jumps to its new place instead of moving there.

The 3D view is for the screen. For paper, export the [rack drawing](export.md#rack-drawing).
