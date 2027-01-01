# What to do next with a rack

NexMap gives each rack a score and suggests what to improve. It is all advice. Nothing stops you.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/racksuggest-dark.webp"><img src="images/racksuggest-light.webp" alt="The suggestions for a rack: its score of 63, the three parts it is made of, and a list of things worth fixing"></picture>

## The health score

Choose a rack and look at **Health**. It is a number from 0 to 100, made of three parts that count the same.

| Part | It is lower when |
| --- | --- |
| **Capacity** | The rack is over its power or weight cap, gear is deeper than the rack, or it is more than 90% full |
| **Redundancy** | Devices have no power, or go dark if a feed fails, the two feeds carry very different loads, or a strip or UPS could not carry on alone |
| **Cabling** | There are findings about cables, links of the diagram that no cable carries, or cables without a length that NexMap could estimate |

80 and more is good, and below 50 is poor. The line under the number names the largest risk, and gear without power before all others.

Redundancy goes by the same test as [If a feed fails](rack-power.md#see-what-a-feed-failure-does), so by what is in use. **No risks** means that nothing in the rack goes dark, whichever feed fails. Gear that has no power even now weighs more than anything a failure could do. A rack with some never counts as good. A device with two cords of which one finds no outlet counts as being on the other feed alone. Gear for which you have not said a feed counts as being on feed A. Choose **A and B** if it has two cords. Panels, shelves and other gear without a cord do not count.

A rack has no score without a power strip, unless a UPS with outlets [carries a feed](rack-power.md#ups-units), or every cord in it is drawn to an outlet. It says **Not weighed yet: no power strip is in use in this rack**, whether you have not planned its power yet or took the last strip out. **Add PDU on feed A** among the suggestions puts one in. Until then nobody can say what goes dark there when a feed fails, and **What helps most?** and the test of a feed say so.

A drawn cord counts where you drew it. Pull it, and the supply still counts on that feed. For an undrawn cord, NexMap looks for a nearby free outlet on its feed. The line under the parts says how many cords are undrawn, and says when only one feed has a cord drawn. Taking out a cord, outlet or strip only raises the score if it fixes a problem, such as a bad cable, an overloaded strip or gear that needed a free outlet.

If a power strip or a UPS has no rating, or gear does not say what it draws, NexMap cannot tell whether what is left can carry the load. It then says so under the parts, and **No risks found. Not everything is known.** in place of **No risks**. Where nothing in a rack says what it draws or weighs, **Power** and **Weight** are *not known*.

Devices without an asset tag, or with neither maker nor model, are mentioned under the parts. They do not lower the score.

Every finding about cables takes 25 points off **Cabling**, so four bring it to nothing. Links touching this rack that no cable run carries take off their share. If half have no run, that is 50 points. **Suggestions** counts missing runs across the design. It lists links that share a cable separately. A busy rack can have a low score because of a few small things.

## Suggestions

Choose **Suggestions** at the top right, or press the number beside it. They come in groups:

- **Fix first**: something is wrong, such as a rack over its power cap.
- **Worth fixing**: a risk, such as devices on one power feed.
- **Good to know**: nothing is wrong.

Click a suggestion to go to what it is about. Some have a button, such as **Estimate lengths**, **Fill in depths**, **Balance feeds**, **Add PDU on feed B** or **Move to U12**. Links that have no cable yet have **Patch from the diagram**, which lists the cables before it adds them. **Take all 8 along** sets ports to the VLANs of the [cables you moved](rack-moves.md#another-vlan) there.

**Fix all safe** presses the buttons that only fill in blanks: missing lengths, and the depths of known models. It moves nothing.

## What helps most when a feed fails

Choose **What helps most?** above the suggestions. The list has the few things that keep most of your gear on when a power feed fails, the best first: a spare supply that only has to be plugged into the other feed, a strip on the feed that has none, or a second supply for an empty bay.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/rackwhathelps-dark.webp"><img src="images/rackwhathelps-light.webp" alt="The list of what helps most beside a rack: a power strip on feed B, shown on the rack where it would go, with the three devices it keeps on marked in green"></picture>

Each line says what goes dark today and what stays on with it. If something on the network hangs on that gear, it is counted too. Gear can stay on and still lose the internet, because what it hangs on goes dark. Then the line says that as well. Gear that has no power even now goes before all else: if no outlet is left for it, the first line is the strip that turns it on. Point at a line to see it on the rack, and choose **Add it** to do it, or **Make a task** to do it later. It covers all racks of the project, and goes by the same test as [If a feed fails](rack-power.md#see-what-a-feed-failure-does).

Under **Health** on the diagram, the same button covers the [links and devices of the network](health-and-tests.md#what-helps-most) as well.

## What is checked about a wall rack

- Its gear weighs more than its **Weight cap**.
- It has gear in it and no weight cap, so nobody can say whether the wall holds it.
- Gear is deeper than the cabinet.
- Gear sits on the rear of a cabinet that is screwed flat to the wall.

## What is checked about a vertical bracket

The same, and how the gear in a [vertical bracket](rack-areas.md#vertical-brackets) hangs:

- Gear is longer than the bracket.
- Gear is on the rear or on side rails, where a bracket has nothing to hold it.
- Gear reaches down to the floor.
- Its fans blow at the floor from less than 300 mm.
- Its ports face up more than 1,800 mm above the floor, or face down less than 300 mm above it.

NexMap says the last three only when you have typed how high the bracket hangs. It also needs the depth of the gear, and for the fans its **Airflow**. It never guesses them.

## What is checked about cabling

- Cables that close a loop between switches. Without spanning tree, a loop floods the network. A server joined to two switches is not a loop, and nor is a stack: its switches count as one.
- A device, or a single cable, that the cabled network depends on.
- Ports with more than one cable, and cables to a port that is gone.
- Cables between ports that do [not fit](rack-cabling.md#what-fits-what), such as a power outlet and a network port. **Remove the cable** takes them out.
- Cables that take [something in between](rack-cabling.md#something-in-between), such as a module that is not there. A button puts it in, for one or for all of a kind.
- Cables you connected as they are, and cables that are longer than [their kind reaches](rack-cabling.md#how-far-a-cable-reaches). These three are notes, and do not lower the score.
- Ends that disagree on speed or VLAN.
- Phones, access points and cameras on a port without PoE, and what needs a VLAN on a port that names none. Where nothing says whether a switch gives PoE, that is a note and does not lower the score.
- Cables on gear that is in no rack, and cables between racks without a length.
- Cables [between rooms](rack-areas.md#cables-between-rooms) whose length is not known.
- Runs that go nowhere. Often a panel port is not wired through to its rear.
- Cable managers that are too full, and busy gear with none near.
- Gear that blows air the other way from its neighbours.

**Make a task** under a suggestion puts it on the list of the project, and [NexMap ticks it](tasks.md#make-a-task-of-what-nexmap-finds) when the racks are right.

## Compare the diagram with the cabling

The diagram says what should be joined. The cables say what is. Choose **Drawn against patched** in the menu with three dots, or **Diagram** in the lists.

| State | Meaning | What you can do |
| --- | --- | --- |
| **Agrees** | Drawn and patched alike | Nothing |
| **Not patched** | Drawn, with no cable | **Patch**, or **Remove link** |
| **Other ports** | The cable is in other ports than the link says | **Use these ports** |
| **Other device** | The cable goes to another device than the link | **Use this device**, or **Remove link** |
| **Port in use** | The cable in the port of this link has another link already | **Remove link**, or **Join the two** |
| **Not drawn** | Patched, and missing from the diagram | **Draw**, or **Remove cable** |
| **Goes nowhere** | The cable does not reach a device at both ends | **Remove cable**, or finish the run |
| **Not in a rack** | One end is not in a rack, so there is no cabling to compare | Nothing |
| **Power** | A power cord, which a diagram does not show | Nothing |
| **Console or USB** | A cable for setting up or for a keyboard, which it does not show either | Nothing |

If a cable takes [something in between](rack-cabling.md#something-in-between), **Patch** asks what. **Settle all** adds what is missing on either side, or takes links to where their cables are. If only one port is named, NexMap checks that port and leaves **Any port** at the other end. It never removes anything. If two lines want one port, it leaves the second for you.

When you [move a cable](rack-moves.md), its link goes along. In a project from before 0.9.0 they may be apart: **3 links are drawn on other ports than their cables**, or **go to other devices than their cables**, stands among the suggestions then. **Show them** opens this list, and **Settle all** puts them right. Two links for one cable it leaves to you: **Join the two** keeps one, with what both of them say. Until then the sheet and the documentation say in one line that such links are there, and the CSV of the links has where the cable runs.

For a device on the diagram that is cabled in a rack and has no link yet, its details can offer **Draw its link** or **Draw its 3 links**, for example.

Gear that is not on the diagram at all has to go there first: see [Put rack gear on the diagram](rack-designer.md#put-rack-gear-on-the-diagram).
