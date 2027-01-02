# Privacy and the network

NexMap works on your computer. There is no account, no cloud and no telemetry. What you draw stays with you.

## When NexMap uses the network

For one thing only: new versions of itself.

| When | What it does | With whom |
| --- | --- | --- |
| You choose **Check for updates**, or once a day if you agreed to that | Reads a small file that says which version is the newest | GitHub |
| You choose **Download** | Fetches the new version | GitHub and its file servers |

NexMap asks before it looks for the first time. If you choose **Only when I ask**, it never looks by itself.

As with any website, GitHub sees your network address and that the request comes from NexMap, with its version. NexMap sends nothing else: no number that stands for you, nothing about your computer, and nothing about your designs. Every download is checked against a signature.

The **Flatpak** has no permission to use the network at all.

NexMap **from the Microsoft Store** connects to nothing. The Store brings new versions, often later than the download page. It knows which apps you have from it, as Microsoft's [privacy statement](https://privacy.microsoft.com/privacystatement) says. NexMap's authors see from the Store only how many people got the app and how it ran, without names, and only as far as you let Windows send such figures.

## When NexMap opens your browser

Some buttons hand an address to your browser. NexMap itself connects to nothing then.

- **Read the guide** opens this guide on the website.
- **Open the download page** opens the page with new versions.
- **Report a problem** opens a form with the text you agreed to. Nothing is posted until you post it there.
- Links in the notes about a new version lead to the project's own pages.

## What NexMap never does

- It does not scan or contact your network. Addresses in a design are only text to it.
- It does not log in to your switches. [Command output](import-from-devices.md) is what you copied yourself.
- It does not fetch anything a file asks for. Pictures are inside the project, and links in an imported file are not followed.
- It does not send reports when it crashes. It keeps a short note on your computer and offers it to you the next time. The note says where in NexMap's own code it went wrong, and holds nothing from your design.

## What is kept on your computer

- Your projects, as files in your library folder.
- In the app's own folder: the project list, tasks, versions, unsaved work, settings, your name, and the logo for new projects if you chose one.

[Where everything is kept](saving.md#where-everything-is-kept) says where these folders are. Anyone who can use your account on the computer can read them. For designs that others must not read, [set a password](passwords.md).

## Delete all of it

There is no copy anywhere else, so what you delete is gone.

1. [Remove NexMap](update.md#remove-nexmap).
2. Delete the library folder, and the app's own folder. This holds the list, versions, unsaved work and settings.

To delete one project for good, move it to the trash and empty that.

## What you give away

An exported file goes where you put it, and says what it says. Before you send one:

- An [interactive page](export.md#interactive-page) leaves out serial numbers, notes and prices. A [list of devices](export.md#lists-for-a-spreadsheet) does not.
- A drawing or an interactive page has the address of each device unless you switch **Addresses** off. The documentation, the lists and the package have them [either way](export.md#addresses-on-a-drawing). See [what a file holds](what-a-file-holds.md), also [without names](what-a-file-holds.md#without-names).
- Your name stands on some exports: see [Your name on it](export.md#your-name-on-it).
- For someone who may not know whose network it is, use a [safe copy](passwords.md#save-a-safe-copy). Its addresses are others.
- A [logo](logo.md) and the name of the organisation say whose design it is. Switch **Logo** off, or use a safe copy.

An SVG file that you put on the diagram goes along with all that is in it, also what is covered or hidden. If that matters, use a picture without clear (transparent) parts, such as a JPEG or a screenshot.

Photographs you put in a design lose the note of where they were taken. [What happens to a picture](logo.md#what-happens-to-a-picture) says how logos are read.

## Passwords in a design

Do not write passwords into a design. A project file is ordinary text, and it is copied, sent and printed.

- **What you type or paste into a note, a name or a task is never changed.** When you leave the field and a line in it looks like a password, NexMap says so under it, once. **Take it out** removes it, and **Undo** brings it back.
- **What you bring in as a list or a file is looked through first**: a typed list, a table, a drawing, a Compose file, what a switch answers. NexMap leaves out what it recognises, such as `password: …`, settings like `DB_PASSWORD=…`, private keys, sign-ins in links or written as `admin / …` with a word of letters and digits or signs, and a row that is called `Wi-Fi password` or the like. It shows you each one, with a box to keep it. If NexMap cannot tell where a password ends, it also leaves out what follows. It can stop at something it recognises after a comma, such as an address. Otherwise it can go to the end of the line. It says when it leaves out more. Where a password stands in the name of a thing, the thing comes in, and the name loses it.
- **Before you export**, it says how many lines look like passwords and where, and [leaves them out](export.md#lines-that-look-like-passwords) unless you want to keep them.

Device notes can appear in the device CSV with **Notes** on, the typed list and the sheet, including the sheet in the HTML documentation. In a [handoff package](export.md#handoff-package), check the inventory, sheet, documentation and project file. A password-protected project in the package keeps all its notes. A [safe copy](passwords.md#save-a-safe-copy) leaves out device and port notes.

NexMap looks for a word such as password, PIN, code, token or network key, in several languages, and for something after it in the same sentence that looks made up, like letters with figures. It also finds settings such as `TEST_PASS` and sign-ins. A plain word after `Guest Wi-Fi:` stays, as it may be the name of the network. It may leave out an ordinary word, such as a name after `Password:`. And it can miss a password: one of plain words, a number or a word that nothing announces, one after a word with a typing error, or a plain word after `admin / …`. Look through each file before you share it.

Versions before 0.8.0 could join the lines of a note when you opened Racks and saved, so a password may stand right after another word: NexMap finds most of those too, but not a short number or a plain word with another word right behind it, nor `aws` right after a small letter. Where two passwords ran together, it may find only the first. So look through notes that had several lines.

**Take it out** cleans the project as it is now. Its [earlier versions](versions.md) on this computer still have it. To be rid of those as well, open **Version history** and choose **Delete** at each version from before. [Backups](saving.md#make-backups) and copies you gave away have it too, and nothing can take it out of them. So change a password that has been in a file you shared.

## See for yourself

NexMap is open source, under the MIT licence. The [code](https://github.com/NetBlueprints/nexmap) is public. One part of it, called `nexmap-update`, is the only one that uses the network.

This guide is on a website. The website is not the app, and has a privacy page of its own.
