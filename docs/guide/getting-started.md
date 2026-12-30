# Make your first project

In about ten minutes you draw a small network, give it addresses, see what NexMap thinks of it, and save a picture. Install NexMap first: see [Install NexMap](install.md). On a Mac, press <kbd>Cmd</kbd> where this page says <kbd>Ctrl</kbd>.

[<picture><source media="(prefers-color-scheme: dark)" srcset="images/film-first-network-dark.webp"><img src="images/film-first-network-light.webp" alt="Film, no sound: a new project, six devices drawn and linked, and a name for it"></picture>](https://nexmap.xyz/docs/desktop/getting-started/#film-first-network)

## Start a project

1. In the project library, choose **New project**, or press <kbd>Ctrl</kbd>+<kbd>N</kbd>.
2. NexMap asks what you would like to make:
   - **Network diagram**: what is connected to what. Choose this one now.
   - **Rack design**: gear in racks. See [Put a rack together](rack-designer.md).
   - **Both together**: one project with a diagram and racks that share the same gear.
   - **Lifelines**: what runs on your machines, and what stops without them. See [What runs on your machines](services.md).
   - **Start from a floor plan**: where things stand in your building. See [Whereabouts](whereabouts.md).
   - **New to NexMap?**: a small office with [one mistake to find](examples.md#new-to-nexmap-find-the-mistake), if you would rather try before you draw.
3. Choose **Blank**. The others are [ready-made designs](examples.md) to change.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/start-dark.webp"><img src="images/start-light.webp" alt="The question What would you like to make, with two large choices, Network diagram and Rack design, and Both together, Lifelines, Start from a floor plan and an example for beginners below them"></picture>

An empty drawing opens. It is a file already, called Untitled, in your library folder.

The arrow keys move between the choices, <kbd>Enter</kbd> chooses and <kbd>Backspace</kbd> goes back. What you made last is under the keyboard the next time. **New network diagram**, **New rack design** and **New project of what runs** in [Search and commands](network-designer.md#search-for-anything) skip the question.

You are not tied to your choice. The middle of the bar at the very top has **Add racks** or **Add a network diagram**, **+ Lifelines** and **+ Whereabouts**, whenever you want another side.

4. Click the name at the top left and type `Harbour office`.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/empty-dark.webp"><img src="images/empty-light.webp" alt="An empty drawing, with the words Draw your network, and buttons to start from a ready-made design"></picture>

## Add devices

1. Drag **Internet provider** from the library on the left onto the drawing.
2. Double-click an empty place below it, type `fire` and press <kbd>Enter</kbd>. A firewall appears there.
3. Add a **Switch** under the firewall, two **Desktops**, and a **Server**.
4. Double-click the name of a device to change it. Call the switch `SW-1`.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/add-dark.webp"><img src="images/add-light.webp" alt="The list that opens where you double-click, with a box to search every type of device"></picture>

You need not be careful about where things go. NexMap tidies later.

## Join them

1. Press <kbd>C</kbd>, or choose **Connect** in the bar at the top.
2. Drag from the internet to the firewall, then from the firewall to the switch, and from the switch to each of the others.
3. Press <kbd>Esc</kbd> to go back to selecting.
4. Choose **Arrange in rows** in the **More** menu (three dots) at the top. The drawing falls into place, with the way in on top.

## Give them addresses

1. In the bar below the drawing, open **IP plan**.
2. Choose **Add a subnet**. Type `192.168.10.0/24` as its range, `Office` as its name and `192.168.10.1` as its gateway.
3. Click the firewall. In the inspector on the right, type `192.168.10.1` as its **Management address**.
4. Click an empty place, then choose **Assign addresses** in the IP plan. Every device that still needs an address gets one.

## See what NexMap thinks

Look at the bottom left. It says **All clear**, or how many errors and warnings there are. Click it to see them. Many have a button that puts them right.

Then choose **Test** in the bar at the top and click the switch. Everything that would lose its way out goes red. Click the switch again to bring it back, and choose **Done**.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/stress-dark.webp"><img src="images/stress-light.webp" alt="A stress test: a switch has failed, and the eight devices behind it are marked as cut off"></picture>

[Checks](checking-your-design.md) and [Failures and paths](health-and-tests.md) explain what you see.

## Save it and take a picture

1. Press <kbd>Ctrl</kbd>+<kbd>S</kbd>. The word at the bottom left becomes **Saved**.
2. Choose **Export**, or press <kbd>Ctrl</kbd>+<kbd>E</kbd>.
3. **Diagram** is chosen already. Choose **Save as...** and pick a place.

The arrow at the top left takes you back to the library. Your project is there, with a small picture of it.

## Where to go next

- [Describe your devices](devices.md) and [your links](connections.md) in more detail. The more a design says, the more NexMap can check.
- [Put a rack together](rack-designer.md) for the same network.
- [Tell NexMap your rules](rules.md), such as "every camera lives in CCTV".
