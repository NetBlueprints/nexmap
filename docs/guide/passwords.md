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

A [safe copy](#save-a-safe-copy) leaves out device and port notes. Other exports can include them. NexMap can [miss a password in a note](privacy.md#passwords-in-a-design). Look through the files before you share them.

If an earlier project list is still on the computer, NexMap says **Older copies are not protected**, and offers **Delete the old list**.

### Change or remove the password

Run **Protect with a password** again, and choose **Change it** or **Remove it**. When you remove it, the file is saved again without protection. Versions from before a change may ask for the earlier password. The list marks them with **Earlier password**.

## Save a safe copy

Want to ask a vendor or a forum about your network, without telling them whose it is? Choose **Save a safe copy**, or **Safe copy** in the export window. The copy is a project with the same shape and none of the identity.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/safecopy-dark.webp"><img src="images/safecopy-light.webp" alt="What a safe copy replaces, leaves out and keeps, words about gear that you can let through, and what becomes of each device's name"></picture>

| Replaced | Left out | Kept |
| --- | --- | --- |
| The project's name | The [logo](logo.md) and the organisation, serial numbers, asset tags, owners | The layout and the cabling |
| Names of devices, racks, places and zones | Circuit numbers, VLAN names, descriptions, notes | Port names such as Gi1/0/24, VLAN numbers, speeds |
| Port names that say more than which port, such as “Till 3”, become names like “port 3”. Every address, its last number too, also where it is the name of a port. What shared a subnet still does, and a gateway is still one | Pictures, rules and prices | Sizes, watts, cable lengths and colours, and where things are on the diagram |
| Makers, models and parts that NexMap does not know, with a word such as "a model" | [Floor plans](whereabouts.md), unless you want them in it | Makers and models that NexMap knows, if you like |
| | The kinds of things you switch off, such as cameras | Things on hidden layers. The window says how many |

You see what each name becomes before you save. The new addresses are random each time, and none of them is one that your project has. Whoever knows one of your ranges can guess those next to it. The last number is drawn at random as well, so by chance it can come out the same. In a large range that is rare. In a small one, such as an IPv4 /29 or /30 or an IPv6 /126 or /127, there is little to choose from, and it happens often. If a private range is too full to keep the new addresses apart from the old ones, NexMap leaves out any that would match an address in the design. The window says how many.

These stay, as they mean the same in every network: 0.0.0.0, 127.0.0.1, addresses that begin with 224.0.0 or 255, ::, ::1 and fe80::1, and ranges as wide as all private addresses, such as 10.0.0.0/8.

A VLAN field of a cable stays if it holds only numbers with commas and ranges, such as "10, 20-29".

**Keep makers and models** is on at first, because a vendor may need them. What is built in, such as disks and memory, goes along too: its kind, how many there are, and its size. They also say which known faults your gear has. Turn it off for a public place.

Anything can be written in these fields, such as "NAS (Anna)". So only names that NexMap has in its own lists stay by themselves. The others are listed under **Words about your gear**, each with a switch that is off. If one seems to hold an address, a serial or circuit number, or the name of a person, a device or a place, NexMap may say so, but it does not find everything. Read the list yourself, and switch on only what others may see.

Under **Show**, each kind of thing has a switch, and what is on is in the copy. **Cameras** is always there if you have some. They are in the copy until you switch them off, and the window says how many. **More kinds** shows the rest if there are many. Kinds that are off are left out of the diagram, racks, cables, Lifelines and any floor plans in the copy. Their VLAN number and range stay, without a name. The window says how many. A camera that is drawn on the picture of a floor stays there, so leave that picture out as well.

What you left out of one copy, the next copy of the same project leaves out too, and the window says **Left out as before**. That goes for kinds and for makers and models. Switch one on, and it is in that copy only. NexMap remembers this on your computer, not in the project.

**Floor plans** is off at first in every copy, as they show where cameras and doors are. If the last copy had them, the window says so. Turn it on, and the copy has the shape of the rooms and where things stand. The rooms have their true shape and size, and north is right. Someone who knows the building can recognise it.

**Their pictures too** adds the drawings under them. Each is made anew from what the floor shows, as a picture of plain pixels. What is covered, hidden or outside the floor is not in it, and neither is where a photo was taken. What you can see can be read, such as a name in the title, so the window shows each picture as it goes out. Words in a colour that is nearly white are hard to see there, and can still be made out.

> [!NOTE]
> Someone who already knows your network may still recognise its shape. Two copies of one design can be matched with each other by where things are. Look at the copy before you send it.

Your own project does not change.

## Which one?

| You want to | Use |
| --- | --- |
| Keep others from reading the file, if it is lost or stolen | A password |
| Send a design to a colleague who may see everything | A password, told to them another way |
| Show a design to someone who may not know whose it is | A safe copy |
