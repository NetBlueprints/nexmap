# Passwords and safe copies

Two ways to keep a design to yourself: lock the file with a password, or give away a copy that says nothing about you.

## Protect a project with a password

1. Open the project. Choose **Protect with a password** in **Search and commands**, or click **No password** at the bottom left of the export window.
2. Type a password twice. It needs at least 8 characters. Four or five random words are easy to remember and hard to guess.
3. Tick **I have written it down somewhere safe**, and choose **Set password**.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/password-dark.webp"><img src="images/password-light.webp" alt="The window to set a password, with a warning that a lost password cannot be recovered"></picture>

> [!WARNING]
> **A lost password cannot be recovered.** Without it nobody can open the project: not you, not the authors of NexMap, and there is no way to reset it. Write it down and keep it apart from the computer, or use a password manager.

### What the password protects

- The project's file. It is encrypted with AES-256.
- What the library keeps about the project: its picture, logo, client, notes, tasks, versions and unsaved work.

### What it does not protect

- **The name of the file, its status, tags, folder and dates, and how many tasks it has.** They show in the library without the password.
- **Files you exported.** Pictures, documents and lists can be read by anyone who has them. Only `project.nexmap` in a [handoff package](export.md#handoff-package) stays protected.
- **Older copies.** If you sent the file to someone before, or have it in a backup, that copy is as it was.
- **An open project.** While you have it open, whoever sits at your computer can see it.

If an earlier project list is still on the computer, NexMap says **Older copies are not protected**, and offers **Delete the old list**.

### Change or remove the password

Run **Protect with a password** again, and choose **Change it** or **Remove it**. When you remove it, the file is saved again without protection. Versions from before a change may ask for the earlier password. The list marks them with **Earlier password**.

## Save a safe copy

Want to ask a vendor or a forum about your network, without telling them whose it is? Choose **Save a safe copy**, or **Safe copy** in the export window. The copy is a project with the same shape and none of the identity.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/safecopy-dark.webp"><img src="images/safecopy-light.webp" alt="What becomes of each device's name in a safe copy, and lists of what is replaced, left out and kept"></picture>

| Replaced | Left out | Kept |
| --- | --- | --- |
| The project's name | The [logo](logo.md) and the organisation, serial numbers, asset tags, owners | The layout and the cabling |
| Names of devices, racks, places and zones | Circuit numbers, VLAN names, descriptions, notes | Port names such as Gi1/0/24, VLAN numbers, speeds |
| Every address, its last number too, also where it is the name of a port. What shared a subnet still does, and a gateway is still one | Pictures, rules and prices | Makers and models, if you like |
| | [Floor plans](whereabouts.md), unless you want them in it | |
| | The kinds of things you switch off, such as cameras | |

You see what each name becomes before you save. The new addresses are random each time, so nobody can work out the real ones. In a very small range, such as one with two addresses, there is little to choose from, and an address can keep its last number.

**Keep makers and models** is on at first, because a vendor may need them. They also say which known faults your gear has. Turn it off for a public place.

Under **Show**, each kind of thing has a switch, and what is on is in the copy. **Cameras** is always there if you have some, and **More kinds** shows the rest if there are many. Kinds that are off are gone from everything in the file: the diagram, the racks, the cables, what runs on them, and the floors if those are in it. The window says how many. A camera that is drawn on the picture of a floor stays there, so leave that picture out as well.

**Floor plans** is off at first, as they show where cameras and doors are. Turn it on, and the copy has the shape of the rooms and where things stand. **Their pictures too** adds the drawings under them. Only the part that a floor shows goes along, really cut out and not just hidden. What is written in that part can be read, so look at it first.

> [!NOTE]
> Someone who already knows your network may still recognise its shape. Look at the copy before you send it.

Your own project does not change.

## Which one?

| You want to | Use |
| --- | --- |
| Keep others from reading the file, if it is lost or stolen | A password |
| Send a design to a colleague who may see everything | A password, told to them another way |
| Show a design to someone who may not know whose it is | A safe copy |
