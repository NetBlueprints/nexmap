# What stops if something fails

Once [Lifelines](services.md) knows what runs where and what needs what, it can say what stops when a machine, a line or the power fails: at once, and when the batteries are empty. On a Mac, press <kbd>Cmd</kbd> where this page says <kbd>Ctrl</kbd>.

## Ask

Choose something and then **What stops without it?**, or run **What stops if…?** (<kbd>W</kbd>). Hold <kbd>Shift</kbd> and press more to ask about several at once.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/servicesstops-dark.webp"><img src="images/servicesstops-light.webp" alt="The wall sockets are off. After 25 minutes the battery is empty and 41 more services stop. The details say who notices, and what would help"></picture>

- What stops turns red, and so does the way there. The line on top has the answer in a sentence.
- **When** says what stops at once and what stops when a battery is empty. Press a line to see that moment.
- Gear that has no power in its rack, because [no outlet is left for it](rack-power.md) or the power strips it waits for are only planned or out of use, is off before you ask, and so is what runs on it. The plan shows it like that and says why. It does not count as stopping.
- What still runs can have lost the rest all the same: see [cut off, without internet, and in parts](#cut-off-without-internet-and-in-parts).
- **Not known** lists what may stop or go on, with what is missing for an answer: see [when it is not known](#when-it-is-not-known).
- **Who notices** says for each person or team what they miss. NexMap can only tell it of those who have something under what they use, or a device they sit at. Where nobody has, it says **Not said who uses this**, and never that nobody notices.
- **Who looks after it** names those who look after the services that stop. Whether they use them as well is not taken from that.
- **What would help** has one piece of advice.
- **Bring back in this order** is for afterwards. What others wait for comes first, and nothing before what it needs, whether or not the way between them is drawn. Among the rest, **After a power cut** in the details of a service says which comes first. **Show more** opens the whole order. It says if services need each other in a circle. It names those left out because it is not known whether they stop, including services without a machine. The [sheet](sheet.md) and the interactive page take their order from here.

### What to start first after a power cut

Press **What to start first after a power cut** with nothing chosen. You also find it in **Search and commands**, from the sheet and from Rooms too. It asks what stops without the wall sockets, and shows the whole order before the rest of the answer. To have it on paper, export the [plan](export.md#lifelines) as PDF, or the documentation.

**Put it back**, or <kbd>Esc</kbd>, ends it. Asking changes nothing in the design.

## What carries the most

With nothing chosen, **What carries the most** lists what takes the most with it. That is where a spare is worth its money. In a design with thousands of devices it takes a moment, and you can go on working meanwhile.

> [!NOTE]
> The answer is as good as what is written down. A need that nobody has noted is not in it. How long a battery lasts is an estimate from its size and load.

## Cut off, without internet, and in parts

- **Cut off**: it runs, has lost the internet line, and is together with less than half of what still runs in its network. Where no internet line is drawn, it has nobody left to talk to. A router or firewall that is left alone there is not counted: it is the way out itself, and still there.
- **Without internet**: it runs, has lost the line, and is still together with at least half of its network, and with at least one other device.
- **The network falls into parts**: two or more groups of devices still work among themselves, and none reaches another. NexMap says how many parts there are, how large they are, and which devices are in each. If more than one part has an internet line of its own, they may still reach each other over that.
- **Reach no router**: no internet line is drawn, and these devices no longer reach a router that they had. NexMap says that, and not that anybody lost the internet, because it cannot know. The same goes for a firewall or a load balancer, each with its own number.

Only if none of this happens does it say **Nothing else stops**.

### A second way to the internet

- Where an internet line is drawn, a modem and an ONT are gear like any other. If you have a second line, draw it, with an **Internet provider** of its own, and it counts.
- A satellite terminal and a cellular router count as a second way out by themselves, unless the line comes through them, directly or over boxes that only pass it on. The answer then says that *the line behind* them *is not drawn*, and that NexMap takes it that it works. If it is the internet itself that is gone, they do not help. If you draw no line at all, a modem, an ONT and a satellite terminal are where your network goes out.

> [!TIP]
> NexMap takes it that a link whose type is **VPN** still works when the internet line of one site fails, and says so. A VPN needs the internet line at both ends, so check the site whose line failed.

The count in **What carries the most** and on the sheet works like [Health](health-and-tests.md). If the network has a way out, such as an internet line, a cloud, a router or a firewall, it counts devices that can no longer reach any way out. Otherwise it counts devices outside the largest group left, or all of them if that group is less than half. It looks at the cables in the racks as well, and Health only at the diagram. So if your racks have cables that the diagram does not show, the two numbers can differ, and Health then adds *as drawn on the diagram*.

People notice as soon as the first thing they use is gone, whether it stops or is out of reach.

> [!TIP]
> Draw what is on the internet behind the internet line, and your own data centre as devices, not as a cloud. A cloud, a VPC, a cloud subnet, an internet or NAT gateway, a route table, a security group, a managed database, a serverless function and a CDN stand at a provider. They have their own power, are not counted as devices of yours, and never stop because your line does: only you no longer reach them. If nobody here reaches a service there any more, NexMap says that it runs and nobody here reaches it. If you draw no internet line, a cloud stands in for it.

## When it is not known

NexMap says that something stops only if that is certain. If the answer hangs on something that is not written down, it says **Not known** and names it:

- a link on the diagram has no cable in the racks, although the gear at both ends is cabled to something else,
- a device has no cable, or its part of the network is not joined to the rest,
- a service has no machine,
- it is not known what a device draws, and a UPS or a power strip could be overloaded by it. NexMap names the devices whose watts are missing.

A button beside each leads to the place where you fill it in. What a device draws is under **Watts it draws** when you choose it. If only the battery size or its load is missing, NexMap still says what stops and that the time is not known.

## What is only planned

What is planned keeps nothing going: a spare that you have not bought yet cannot step in. It is not told as affected either. NexMap says how many planned devices are not counted, and how many planned services would stop too. None of them is drawn as stopped, or stands in the order to bring things back. [Health](health-and-tests.md) counts them, and says so beside its numbers.

A design for a new site is planned as a whole. As long as no device of yours is in use, NexMap answers for the finished job, and says so: *No device here is in use yet. This is how it will be once all that is planned is built.* The provider and its line are not devices of yours. What you add to such a design by hand is planned too. What you import is not, unless the file says so. Once a device is in use, the planned gear is left out. **Not set**, **Active** and **Under maintenance** all count as in use. NexMap tells you when you set the first device in use and others are still planned. The [sheet](sheet.md), Rooms and everything you print go by the same rule.
