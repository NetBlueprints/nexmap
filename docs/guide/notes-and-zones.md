# Notes, zones and pictures

Notes explain, zones group, and a picture can lie under it all. On a Mac, press <kbd>Cmd</kbd> where this page says <kbd>Ctrl</kbd>.

## Write a note

1. Press <kbd>T</kbd>, or choose **Note** over the drawing.
2. Click where the note should be. Click a device instead, and the note points at it.
3. Type. Click anywhere else when you are done. A note left empty goes away again.

Double-click a note to change it later.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/write-dark.webp"><img src="images/write-light.webp" alt="A note being written on the drawing, with formatting buttons above it and a dashed line to the switch it is about"></picture>

## Format the text

Select some words and use the buttons, or these keys:

| Format | Keys |
| --- | --- |
| Bold | <kbd>Ctrl</kbd>+<kbd>B</kbd> |
| Italic | <kbd>Ctrl</kbd>+<kbd>I</kbd> |
| Code in the line | <kbd>Ctrl</kbd>+<kbd>E</kbd> |

The other buttons make a heading, a small heading, bullets, numbers or a block of code, and line the text up left, in the middle or right. A device's **Description** has almost the same buttons. It has Underline (<kbd>Ctrl</kbd>+<kbd>U</kbd>) and Struck through, and no headings, code blocks or lining up.

> [!NOTE]
> While you write, <kbd>Ctrl</kbd>+<kbd>I</kbd> is italic and <kbd>Ctrl</kbd>+<kbd>E</kbd> is code. Elsewhere they import and export.

A description from another program may hold links, pictures or styles that NexMap does not show. It tells you so. They stay in the file until you change the text.

## Change how a note looks

With a note selected, the inspector has:

- **Text size**: Small, Normal, Large or Very large.
- **Colour**.
- **Points at**: a device, or nothing.
- **Pointer line**, **Its thickness** and **Its colour**: how the line to the device is drawn.

Drag the squares at the note's edges to resize it.

## Draw a zone

A zone is a shape behind your devices, to show what belongs together: a room, a floor, a department.

1. Press <kbd>R</kbd>, or choose **Zone**.
2. Drag from one corner to the other. A click makes one of a usual size.
3. Type its name.

In the inspector you can change its **Label**, its **Shape** (Rectangle or Ellipse) and its **Colour**. Click its edge, or an empty place inside, to select it. Dragging inside a zone selects the devices in it, so that a large zone is never in the way.

Zones do more than look good. A PDF can have [a page for each zone](export.md#pdf).

## Put a picture under the drawing

A floor plan makes a good background.

1. Choose **Import** and pick a PNG, JPG, WebP, GIF or SVG file. You can also copy a picture anywhere, or take a screenshot, and paste it on the drawing with <kbd>Ctrl</kbd>+<kbd>V</kbd>.
2. When you import a file, choose how strong it shows: **Faint**, **Half**, **Strong** or **Solid**.
3. Leave **Lock it in place** on. The picture then stays put while you draw over it.
4. Choose **Add picture**.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/plan-dark.webp"><img src="images/plan-light.webp" alt="The import window with a floor plan, and choices for its strength and for locking it in place"></picture>

NexMap keeps the picture inside the project, so that the file works on any computer. Large pictures are made smaller, to 4096 pixels on the longest side. Of a picture that moves, only the first frame is used. The place where a photograph was taken, and anything else hidden in the file, is left out.

A padlock in the corner of a picture means that it is locked. Dragging on it selects the devices over it, so you can draw as if it were paper. To change it, click it and choose **Unlock** beside it. Then drag the picture to move it, or its corners to resize it. A picture you paste is not locked. **Lock** it when it lies right.

Where it says **This picture cannot be shown**, the picture is damaged or would take too much of your computer. This can happen in a project from somebody else. NexMap looks at pictures in a process of its own, so one that was made to do harm takes only that along. The picture stays in the file, and you can delete it like any other. If a good picture was cut off, because the computer had no memory left, NexMap reads it once more, and again when you come back to the window.
