# Files and compatibility

A project is one `.nexmap` file. This page says what is in it, and which versions can open it.

## What is in a file

Everything in the design: devices, links, notes, pictures, addresses, places, views, racks, cables and rules. Pictures are inside the file, so it needs nothing else.

These are **not** in it. They belong to the library on your computer: folders, tags, status, tasks, milestones, project notes, versions and settings.

The file is ordinary text in the JSON format, unless it has a password. [FORMAT.md](https://github.com/NetBlueprints/nexmap/blob/main/docs/FORMAT.md) describes it for people who write programs.

## Give a project to someone

Send them the `.nexmap` file. They need NexMap for the desktop, on any system. If they do not have it, export an [interactive page](export.md#interactive-page), which opens in any browser.

## Files from other versions

**Whatever a released version of NexMap saved opens in every later version, with nothing lost.** The authors test this with files from every version before each release.

- **An older file** opens as usual. Before the first save in a newer form, NexMap keeps the old file beside the new one, with a name such as `Office (format 7).nexmap-original`.
- **A damaged file** is repaired as far as possible, and NexMap tells you what it changed. The file as it was is kept as `Office (before repair).nexmap-original`.
- **A file from a newer version** opens if it holds nothing that would be lost. NexMap says so, and keeps what it does not know. Otherwise it asks you to update, and leaves the file alone.

To open a `.nexmap-original` file, copy it and change the ending of the copy to `.nexmap`.

## Desktop and web projects

NexMap for the desktop and the NexMap [web app](https://nexmap.xyz/app/) are separate products. Both call their files `.nexmap`, but **the two kinds do not work with each other**. Each says so and leaves the other's files as they are. There is no way to turn one into the other.

What does work in both:

- Rules files, `.nexrules`: see [Use rules in another project](rules.md#use-rules-in-another-project).
- Lists. Export devices and links from one as CSV, and [import](import-spreadsheets.md) them in the other.
- [NexText](nextext.md). Copy the text from one and paste it in the other.

### NexMap asks where a file is from

Files saved with version 0.1.0 or 0.2.0 do not always say which app made them. If you open one that is not in your library, NexMap may say **This looks like a web project**. If you saved it with the desktop app, choose **It is a desktop project**. Otherwise choose **Do not open it**, and open it in the web app. A project that is in your library already is never asked about.

## Kinds of file

| Ending | What it is |
| --- | --- |
| `.nexmap` | A project, or a safe copy of one |
| `.nexmap-original` | A file as it was before NexMap upgraded or repaired it |
| `.nexrules` | Rules to use in other designs |
| `nexmap-settings.json` | [Settings](settings.md#you-and-your-library) to take to another computer |

## File names

A new file is named after its project. One that was made as `Untitled` in the library folder takes the first real name the project gets, at the next save. After that, renaming the project does not rename the file. A file that you named, or that has a password, always keeps its name. Characters that a system cannot use in a name are left out.

If NexMap is not the app that opens your `.nexmap` files, see [Troubleshooting](troubleshooting.md#a-file-does-not-open).
