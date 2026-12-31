# What a file holds

Every switch in the export window means the same: on is in the file. What is off is not in it: not in the picture, and not hidden behind it either, as details, as a title or for a search. The preview is made from the same copy as the file. These are the choices of the [export window](export.md) that leave something out.

## By export

| Export | Names off | Addresses off | A part of the design |
| --- | --- | --- | --- |
| **Diagram**, **PDF** | No name is in it. What a colour stands for says "VLAN A", "Subnet A", "Room A" or "Maker A". | No address is in it, except one that you wrote on the diagram yourself | Only that part, and only the rules about it |
| **Interactive page** | The same, and a click says "Switch 3". **Names when clicked** puts the names back. | No address is in it, not in the details or in the search either | Only that part. A link that leaves it says "1 link to something that is not in this file". |
| **Documentation**, **Handoff package** | About the drawings only | About the drawings only | Always the whole design |
| **Rack drawing** | Racks are "Rack 1" and rooms "Room A" | Has none | Only those racks. A cable that leaves them says so. |
| **Lifelines** | Each thing says what kind it is, and the list is left out | Go with the names | Always all of it |
| **Floor plan** | Each thing says what kind it is. What is written on the plan under it stays. | Has none | Only that floor. Each [kind of thing](floor-plans.md#give-a-floor-to-somebody) has a switch, and so have racks. What is off is not drawn, not named and not counted. |
| **Safe copy** | Always without names | Always with other ones | [Kinds of things](passwords.md#save-a-safe-copy) can be switched off |

What is on a hidden layer is in none of the drawings, unless you switch **Things on hidden layers** on. The lists have it.

The sheet, the install packet and the lists are there for their names, so they have no such switch. In a list, **Columns** says what is in it, and can leave out owners, serial numbers, prices and notes. For someone who must not see them, use a [safe copy](passwords.md#save-a-safe-copy).

## What stays

- What you wrote or put on the diagram yourself stays. The window says how many texts and pictures there are. Without names, a picture is plain pixels, so nothing goes along that is hidden or covered in it.
- A note beside a rack stays in a rack drawing, and the window counts those too.
- What is written on the plan of a floor can be read, as long as **The plan under it** is on.
- An address in an unusual spelling, or in a picture, is not recognised. Neither is a name such as "nas.example" an address.
- The QR code on a [label](rack-labels.md) has the whole path of a thing, whichever lines the label shows.

## Without names

NexMap suggests a file name that says nothing, such as "Diagram.svg". Type another if you like. A port that is named by an address says "port 3" instead, and ordinary port names such as Gi1/0/3 stay. In a PDF of several pages, the links between them say "VLAN A", as the legend does.

In an interactive page, a click says "Switch 3". Switching **Names and labels** off switches **Addresses** off with it. You can switch them on again. For a clean picture that still tells names to whoever clicks, switch **Names when clicked** on. Then the file holds them. Both are for this file only: NexMap does not remember them, and they are off again the next time.

An SVG and an interactive page tell things apart by ids that nobody sees on the drawing. They are numbers that NexMap makes for that file, so they say nothing.

The logo and the name of whoever made the drawing are left out, and so are title blocks and legends that NexMap put on it, also where you changed their words. So are the [rules](rules.md) in a PDF, as they name things.

## If a file has to be clean

A [safe copy](passwords.md#save-a-safe-copy) replaces names and addresses, and it can be exported in any way you like. Whichever file you send, look it over once: only you know which word gives something away.

## Next

- [Export](export.md)
- [Protect a project](passwords.md)
- [Privacy](privacy.md)
