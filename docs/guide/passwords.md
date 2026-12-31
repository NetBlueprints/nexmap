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

<picture><source media="(prefers-color-scheme: dark)" srcset="images/safecopy-dark.webp"><img src="images/safecopy-light.webp" alt="What a safe copy replaces, leaves out and keeps, words about gear that you can let through, and what becomes of each device's name"></picture>

| Replaced | Left out | Kept |
| --- | --- | --- |
| The project's name | The [logo](logo.md) and the organisation, serial numbers, asset tags, owners | The layout and the cabling |
| Names of devices, racks, places and zones | Circuit numbers, VLAN names, descriptions, notes | Port names such as Gi1/0/24, VLAN numbers, speeds |
| Every address, also where it is the name of a port. What shared a subnet still does | Pictures, rules and prices | Makers and models that NexMap knows, if you like |
| Makers, models and parts that NexMap does not know, with a word such as "a model" | | The last number of an address |

You see what each name becomes before you save. The new addresses are random each time, and NexMap draws again if one of your own ranges comes out. There are only 256 ranges in 192.168, so if you use more than about twenty of them, one of yours can still be in the copy by chance. Whoever knows one of your ranges can guess those next to it.

The last number of an address stays: 10.1.2.25 still ends in .25, and an IPv6 address that ends in ::25 still does. A long ending of an IPv6 address is replaced.

**Keep makers and models** is on at first, because a vendor may need them. What is built in, such as disks and memory, goes along too: its kind, how many there are, and its size. They also say which known faults your gear has. Turn it off for a public place.

Anything can be written in these fields, such as "NAS (Anna)". So only names that NexMap has in its own lists stay by themselves. The others are listed under **Words about your gear**, each with a switch that is off. If one seems to hold an address, a serial number or a name, NexMap may say so, but it does not find everything. Read the list yourself, and switch on only what others may see.

> [!NOTE]
> Someone who already knows your network may still recognise its shape. Look at the copy before you send it.

Your own project does not change.

## Which one?

| You want to | Use |
| --- | --- |
| Keep others from reading the file, if it is lost or stolen | A password |
| Send a design to a colleague who may see everything | A password, told to them another way |
| Show a design to someone who may not know whose it is | A safe copy |
