# Power

A rack usually has two power feeds, A and B. Gear with two power supplies takes one from each, so that either feed can fail. NexMap works out which outlet each cord goes to, how loaded everything is, and what goes dark if a feed fails.

[<picture><source media="(prefers-color-scheme: dark)" srcset="images/film-pull-the-plug-dark.webp"><img src="images/film-pull-the-plug-light.webp" alt="Film, no sound: a power feed fails and a switch goes dark, until it has a second supply"></picture>](https://nexmap.xyz/docs/desktop/rack-power/#film-pull-the-plug)

## See what a feed failure does

Choose **A** or **B** beside **If a feed fails** at the top. The commands are **Fail power feed A** (<kbd>A</kbd>) and **Fail power feed B** (<kbd>B</kbd>).

<picture><source media="(prefers-color-scheme: dark)" srcset="images/power-dark.webp"><img src="images/power-light.webp" alt="Feed A has failed. Ten devices with one power cord are marked as dark in three racks, and the others stay up"></picture>

What goes dark is marked, and the line at the top counts it, with the reasons. **Restore** brings the feed back. Nothing in the design changes.

A rack that has no power strip yet gives no answer. The line then says how many units are *not known*, whether they have one cord or two. Add a strip, and you know.

The test counts strips, UPS units and gear that are planned or out of use as if they were in use. Where there are some, it says how many right beside the answer, such as **1 planned device counts here as if it were in use.** [Lifelines](what-stops.md) leaves them out, so it can say that something stops where this test says that it stays on.

The test does not follow one thing with a [transfer switch](#a-transfer-switch). When the switch goes over to a strip that then has too much to carry, the line says that this strip trips, but still counts the gear in the switch as up. That gear loses its power too. Lifelines follows it, so look there if a strip under a transfer switch trips.

The score, the loads, the watts and the weight of a rack count planned gear on purpose, because they are for planning: they show whether the rack can take it.

The list of [power strips](#lists) and the install packet say the same sentence above the loads. The CSV file has no place for it: its column `load_if_other_feed_fails` counts planned gear and gear out of use as if it were in use.

## Say which feed gear is on

Choose a device. Under **Power** in its details:

| Field | Meaning |
| --- | --- |
| **Feed A**, **Feed B**, **A and B** | Which feeds its cords are on |
| **Draw, W** | How much power it takes |
| **Cord on A**, **Cord on B** | The strip and outlet each cord gets. NexMap chooses the free outlet nearest in height. |
| **If feed A fails** | What happens to it then |

With several devices chosen, you set their feeds together. Gear from the library comes with a usual power draw. Change it if you know better. Gear that does not say what it draws is not in the power of its rack. Under **Capacity**, the details of the rack say how many devices that are.

You can also draw a cable from an outlet to a power inlet, such as a port you named `PSU-A`, to record it. The plugs have to [fit](rack-cabling.md#what-fits-what). Gear from the library has its [supplies](rack-ports.md#power-supplies) and their inlets on the back.

## Gear with its own supplies

A device can have [power supplies as parts](rack-ports.md#power-supplies), each with watts, an inlet and a feed. Then:

- Each supply has a cord and an outlet of its own. **Power cords** lists them one by one.
- The device's draw is shared by the supplies that have power.
- If a feed fails, the device stays up as long as enough supplies are left: one less with **N+1**, half with **N+N**. If the ones that are left cannot carry its draw, it goes dark, and NexMap says so.
- A cable you draw from an outlet to an inlet decides which strip and feed that supply is on. The others follow the plan: on a device set to **A and B**, a supply without a cord counts on the feed that the drawn cords do not use yet, unless you chose a **Feed** for that supply. Each supply says whether its cord is drawn. If not, it says in which outlet it counts as plugged in, that no outlet is left for it, or that the feed has no strip. The details, the lists, the export and the cable tool all name the same outlet.
- After the first cord, NexMap offers the next supply an outlet on the other feed, and never one where other gear is planned. If none is free there, it says so and offers nothing, as two cords on one strip go dark together. You can still draw a cord to any free outlet yourself, and the plan makes room.

## Power strips

Add strips from **Power and cable** in the library. A new strip takes the feed the rack has fewer of. Then fill in its **Rating, A** and **Volts** from the label on the strip, and choose **Single-phase** or **Three-phase**. For three phases, the volts are between two lines.

NexMap then shows **Load now**, **If the other feed fails** and how many **Outlets** are used.

### A transfer switch

A **Transfer switch** from the library has two inputs, one on feed A and one on feed B, and gives power from whichever is there. So gear with one power supply stays on in it when a feed fails. It has no feed to choose. Each input needs an outlet on a strip of its feed, like a power supply. If none is free, the details, the lists and the score say so.

As long as you draw no cord to it, NexMap counts both inputs as plugged in where the rack has a strip or a UPS on that feed. Draw a cord to one input, and only what you drew counts. If a single input has power, or both hang on the same feed, the switch is as good as a strip on that feed: the score, the feed test and the suggestions say so. What it gives goes on through a UPS or a power strip that is plugged into it, and its load counts on the strips that feed it.

A switch from the library has both inlets on its back. One you added with 0.7.1 or before has a single one: add a **Power inlet, built in** to its back under [Ports and parts](rack-ports.md#add-parts) to draw its other cord. With the [cable tool](rack-cabling.md#cable-two-ports), drag from a strip to the switch for its inputs, and from the switch to a device for its outlets.

NexMap plugs gear that hangs on one feed into it first, from the top of the rack down, until its outlets are taken. The lists of cords say **A and B** for those. Fill in its rating too: if it trips, all of that gear goes dark, and so it does if the UPS on the feed that is left cannot carry it.

> [!NOTE]
> A strip without a rating is not checked. NexMap cannot tell that it is overloaded, so give every strip its amps and volts.

## UPS units

In the details of a UPS, choose the **Power feed** that it carries. Until you do, nothing counts as being on it, neither in the racks, in Lifelines nor on the sheet: that it stands in the same rack does not say so. Then the gear in the rack that is on that feed is on it everywhere. If the UPS has outlets, they count like those of a power strip on that feed, after the strips are full. A small rack with a UPS and no strip has a score that way.

A UPS has an **Output, W**: how much it can supply. That is a number in watts, and not the VA on the front. Several UPS units on one feed share its load. If they cannot carry it, everything on that feed goes dark.

## What the words mean

| Word | Meaning |
| --- | --- |
| no rating | Amps and volts are missing, so there is nothing to compare with |
| past 80% | More than 80% of the rating. Many electrical codes allow no more for a load that never stops |
| past 80% if feed B fails | Fine now, but not after a failure |
| trips if feed B fails | The strip cannot carry both halves |
| over its rating | Too much already |

A device with two cords puts half its draw on each. When one feed fails, all of it lands on the other. That is why two strips at 60% are not safe.

## Lists

**Show the power cords** and **Show the power strips** open [lists](rack-handoff.md#lists) of every cord with its outlet, and of every strip with its load. The list of cords says **drawn** for a cord you drew, and **planned** for one that only counts as plugged in there. You can export both.

## What NexMap suggests

Among the [suggestions](rack-checks.md) are strips that are over their rating, feeds with no strip or too few outlets, devices on one power feed, and feeds that carry very different loads. **Balance feeds** moves devices with one cord between the feeds. It leaves cords you drew where they are, and gear in a transfer switch, which is on both. **Add PDU on feed B** adds the strip that is missing. [What helps most?](rack-checks.md#what-helps-most-when-a-feed-fails) finds the one change that keeps most of your gear on. PDU, power distribution unit, is another word for a power strip in a rack.

> [!WARNING]
> These figures help you to plan. They do not replace an electrician, or the rules that hold where you are.
