# Floor plans

In [Whereabouts](whereabouts.md), a floor can have its plan under it: the drawing that came with the building, a scan, or a photo of the sheet on the wall. This page says how to add one, how to give it its size, and what to do when it lies crooked, has more on it than the floor, or is drawn anew. A floor does not need one: you can also draw its rooms on an empty sheet.

## Add one

1. Choose **Add a floor plan**, or drop the file on the drawing. NexMap takes PDF, PNG, JPG, WebP, GIF and SVG. If you have a DWG or another drawing file, save it as a PDF in the program it was drawn with.
2. If a PDF has several pages, choose the one with the floor. The others are there later: choose **Add another page of the same file**, or the plus above the list. A page that is under a floor already names that floor.
3. Say how large it is. Click the two ends of something whose length you know, such as a wall, and type how long it is. Something long is more exact than a door. Drag an end to adjust it. Use **+** to come closer. If the wall on the plan leans a little, NexMap says by how much and offers **Straighten**.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/whereaboutsscale-dark.webp"><img src="images/whereaboutsscale-light.webp" alt="Setting the scale: a line between the two ends of a wall on a floor plan, and a field for how long it is"></picture>

If the page itself says what scale it has, such as 1:50, NexMap offers that, and says how large the sheet would be. It is only taken when you choose it, as pages are often printed at another size. If another page of the same file has a scale already, NexMap offers that first, such as **As Floor 1, 1:100**. It knows of the other page until you close NexMap. If a length makes the floor larger than most buildings, NexMap asks once, as a point is easily left out.

You can also choose **Skip for now**. You can draw, place and find everything without a scale, but nothing has a length. **Set the scale of the floor** is there whenever you know it, also to correct one. Nothing on the floor moves.

If you drop a file while a floor is open, NexMap asks whether it is a floor of its own or the picture under this one. Reading a large plan takes a few seconds, and you can cancel it.

> A photo shows lengths right only if it was taken straight from the front. Taken at a slant, one side of the sheet is smaller than the other, and lengths are off there. **Straighten** turns the picture, but does not change that. If you can, use a scan or the PDF. If the picture may be a photo, an exported floor says so beside its scale bar.

If two floors have the same name, lists add their building, or **plan 1** and **plan 2**.

A plan you add is kept in your project. The file it came from is not changed, and not needed any more.

## Get it to lie right

These are at the right under **Picture**, when nothing on the floor is chosen. Each is one step to undo.

| You want to | Choose |
| --- | --- |
| See the picture less or more | **Strength** |
| Turn it by a quarter | **Turn** |
| Make a crooked scan straight | **Straighten**, then click the two ends of a wall that should be level or upright |
| Leave out the title, or a second floor on the same page | **Crop**, then drag round what is this floor |
| Have the rest of the page back | **Show the whole page** |
| Keep only what is shown, for good | **Throw the rest away** |
| Make a floor of another part of the page | **Another floor on this page** |

The commands for these are **Turn the floor**, **Straighten the floor** and **Show only a part of the page**. **Turn** and **Straighten** turn the rooms and things as well, so that all of it still fits. In dark mode, a white plan is shown dark, with its colours kept.

> **Crop** leaves the rest out of sight. The whole page is still in the project, and goes along when you pass the project file on. **Throw the rest away** takes out what lies outside the part: NexMap asks first, and it is one step to undo. What is covered or hidden inside the part stays in the project. If that must go, take the page in as a picture without clear parts, such as a JPEG or a screenshot, and not as a PDF or SVG. A [safe copy](passwords.md#save-a-safe-copy) has only a picture of what you see.

## When the plan is drawn anew

Choose **Replace** and the new file. The rooms, devices and racks stay where they are, and the new picture lies where the old one was. If it has another shape, NexMap asks you to line it up: click a corner in the picture and then where that corner belongs, and the same with a second corner far from the first. Or choose one of these:

- **Keep the old drawing** puts everything back as it was.
- **Line it up later** leaves the new one where it is. Until you do, the floor has a mark in the list, and an exported file says that lengths in the plan are not true.
- **It lies right** if it does.

**Line up with the rooms**, or the command **Line up the picture with the rooms**, does this at any time on a floor that has rooms.

If another floor shows the same file, as two parts of one page do, NexMap says so until you answer, and **Replace it there too** gives it the new one as well.

If the picture is missing or cannot be read, the floor goes on without it, with all that is on it.

## Give a floor to somebody

Choose **Export** on a floor. The kind [Floor plan](export.md#floor-plan) is chosen already, and the file has the name of the floor, the day, a scale bar and a legend. The legend says how many there are of each kind, and how many of them are planned.

| Choice | Values |
| --- | --- |
| **File type** | PDF, PNG or SVG. A PDF has a page for each floor, turned whichever way makes it larger. A picture has one floor. In all of them the page under a floor is a picture of what you see, so nothing covered or hidden is in it. |
| **Floor** | All of them, or one. It begins with the one that is open. NexMap says which floors are not in the file, and **Take all floors** changes that. |
| **What is on it** | Everything, without cameras, only access points and cameras, only one kind, or only racks. It turns the switches under it for you. |
| **Show** | A switch for each kind of thing, and one for **Racks**. What is on is in the file. If there are many kinds, **More kinds** shows the rest. |
| **Scale** | As large as it fits, or a round one such as 1:50 or 1:100, if the paper has room for it. Print it at 100 %, not fitted to the page, and a ruler is right on it. |
| **Names** | Off, each thing says only what kind it is, and rooms and floors have no names |
| **The plan under it** | The page or drawing under the floor. Only the part that the floor shows is in the file. What is written there can be read, also without **Names**. |
| **Paper** | A4, A3 or Letter, for a PDF |
| **Size** | 1 to 4 times, for a PNG |

What is off is not in the file, and the legend counts only what is there. Your project keeps everything. A camera that is drawn in the plan itself stays, unless **The plan under it** is off.

A floor that has none of it gets no page, and the window says which floors are left out. The next export begins with the kinds and the scale you chose last, as long as NexMap is open. If something is left out that way, the window says how many things, and **Show everything** brings them back.

A name that has no room beside its thing stands a little away, with a line to it. If a name fits nowhere, the window names each thing that has none, and says which paper has room for more. A floor without a scale says **Not to scale** and has no bar.

> Measure with the scale bar. Many plans name a scale such as 1:50, and that holds for the paper they were drawn for. In the exported file the plan has another size, so the bar is what counts, and the file says so under it. If you choose a round scale, it is printed there too.
