# Put your logo on a project

A project can carry the logo of the company it is for, or of yours. It then stands on what you print and send, beside the project's name, and in a presentation. You set it once, and it appears by itself.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/logo-dark.webp"><img src="images/logo-light.webp" alt="The logo dialog over a diagram: a picture for light backgrounds and one for dark, each on its own ground, a field for the organisation, and a switch to use it for new projects"></picture>

## Add a logo

1. Open the project and select nothing. In the inspector, under **Logo**, choose **Add a logo**. In the racks and on the diagram alike, **Logo…** is in the **…** menu at the top too, and under <kbd>Ctrl</kbd>+<kbd>K</kbd>.
2. Under **For light backgrounds**, choose a file, drop one there, or paste a picture you copied. **Ctrl+V** stands over the place that a pasted one goes to: the first that is empty, and then the one you are at with the keyboard. A screenshot can be pasted as well.
3. If your logo has a version for dark backgrounds, put that under **For dark backgrounds**.
4. If you like, type the name of the **Organisation**.

In the library, a [project's details](library.md#a-projects-details) have the logo too, and you can change it there without opening the project. A project with a password, or with unsaved work, has to be opened for it.

**Replace** takes another picture, and **Remove** takes it away. Every change is one step to undo, with <kbd>Ctrl</kbd>+<kbd>Z</kbd> or the arrows at the bottom of the dialog, and also after you have closed it.

If you copied a file in your file manager and pasting finds nothing, your system does not hand the file over. Drop it on the dialog or choose it.

Use a logo you have the right to use.

### One picture is enough

Paper and light screens take the light one, dark screens and dark pictures the dark one. If the one that fits is missing, NexMap takes the other. If that would hardly be seen, such as black letters on black or bright yellow ones on white, it stands on a quiet plate. NexMap shows this in the dialog straight away. It never recolours or stretches a logo.

### Which files

PNG, JPG, WebP and SVG, up to 10 MB and 50 million pixels. Clear and white margins are cut off, so the logo is as large as it can be. A coloured or dark ground is part of the logo and stays whole. A drawing (SVG) or a picture at least 500 pixels wide looks best in print. If a picture is so small that it would look coarse, NexMap says so.

## Where it appears

| Where | How |
| --- | --- |
| [PDFs](export.md#pdf), [rack drawings](export.md#rack-drawing) and [install packets](export.md#install-packet) | At the top right of every page. A page with nothing but the diagram has it at the foot. |
| [Pictures](export.md#diagram) as PNG, JPG or SVG | In a strip of its own under the drawing, on the right. It never covers the drawing. |
| Blueprints | In the title block |
| [Interactive pages](export.md#interactive-page) and [documentation](export.md#documentation) | Beside the title, light or dark as the reader's screen is |
| The [handoff package](export.md#handoff-package) | On everything in it that has a page |
| [Labels](rack-labels.md) | Only if you switch **Logo** on, as labels are small |
| In NexMap | Beside the project's name, on its card in the library, and in a [presentation](present.md) |

The organisation's name stands in the foot of every page, in the title block of a blueprint and under the title of the documentation. In a title block a long name takes two or three lines. Lists for a spreadsheet and Markdown hold no pictures. The documentation as Markdown has the name.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/logoexport-dark.webp"><img src="images/logoexport-light.webp" alt="The export window with a diagram, a logo in the strip below it, and the Logo switch among the choices on the right"></picture>

### Leave it out of an export

Switch **Logo** off in the [export window](export.md). NexMap remembers that for the next time, on this computer. The logo stays in the project, and so in the project file of a handoff package.

## Use it again

- **Use for new projects** gives this logo to every project you start on this computer. The dialog of any project shows which one that is. **Stop using it** ends it, and projects that have it keep it. If the project has a password, the logo is then also kept outside it.
- **Use the logo of another project** shows the logos in your library, and copies the one you choose. Projects with a password are left out.
- A project that you duplicate keeps its logo.

## When it is left out by itself

- A [safe copy](passwords.md#save-a-safe-copy) has neither the logo nor the name.
- A diagram, PDF or rack drawing without names has neither. The export window says so. In a handoff package that goes for the diagram.
- A project with a password shows its logo only once it is open, and never on its card.
- A report of a problem never has it.

## What happens to a picture

A picture file can hold more than you see: where a photograph was taken, who made it, or a script. So NexMap keeps the file out of your project, and draws what is in it anew.

1. It looks at the first bytes to see what the file really is, whatever its name.
2. It reads the picture in a separate process that has nothing else to do. If that takes longer than ten seconds, or you close the dialog, it is stopped.
3. It keeps only the pixels: at most 2,048 on a side and 512 KB, without notes, places, scripts, links or colour profiles. An SVG is kept as a picture too, not as a drawing.
4. The same picture used in several places is in the project once. One that nothing uses any more goes when you save.

Nothing is sent anywhere, and nothing that a picture points to is fetched. In a drawing, web content and pictures from elsewhere are left out, and NexMap says so. When you open a project from somebody else, its pictures are checked in the same way. One that is not what it says is kept in the file and not shown.

NexMap 0.3.0 to 0.5.0 open a project with a logo and keep it, but do not show it.
