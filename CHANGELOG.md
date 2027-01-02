# Changelog

Notable changes, newest first. Versions follow [Semantic Versioning](https://semver.org).

## 0.9.0

Move cables without surprises, order what is missing, and bring in the list of services you have.

- **Move a cable to a port that is in use**: swap the two, or send the other one to a free port. NexMap asks when something
  would end up in another VLAN.
- **The list of materials says what is left to order**, once you say what is there already and what is in stock.
- **Bring a table of services into Lifelines**, from Excel, as CSV or copied. NexMap finds the columns, and asks where a name
  is not clear.

### Lifelines

- **Bring in a table of services**: from Excel, as CSV, or copied and pasted. NexMap finds the columns for the name, what
  it runs on, what it needs, who looks after it, its address and notes, in five languages and by what stands in them, and
  each can be chosen by hand. Several needs in one cell are read the way people write them.
- **The same table again** changes a priority and the order to start in together, and knows from the first time which end
  of your numbers comes first.
- **It asks where a name is not clear**, once for the whole table, with what it could be a press away. Nothing waits for the
  answers, and nothing that is only near is taken by itself. Names you leave open are kept, and Lifelines lists them for
  later.
- **Say what comes first after a power cut.** The priorities of your table say it for each service, or you choose it. What
  something needs still comes before it, and where the two do not agree, NexMap tells you.
- **Nothing is started again before what it needs**, also where services need each other, where they lead back to each
  other through one that never stopped, and whatever you wish to come first. What both of them need comes before either.
- **The order after a power cut names what it leaves out**: the services without a place, and others of which it is not known
  whether they stop, in the documentation as well.
- **A priority that does not fit the others is asked about**, such as "1" among High, Medium and Low. Whatever else of a table
  cannot be read is named, in each column, and "Everything in it was read" stands only where it is so.
- **What to start first after a power cut is one press away**, from Lifelines and **Search and commands**: the whole order, before
  the rest of the answer. The PDF of the plan has it too, after the list of services.
- **A phone, an access point or a camera on a port without PoE has no power in Lifelines either**, and it says why. Until now
  it stood there as plugged into the switch. Where nothing says whether the switch gives PoE, it says "if it gives PoE".
- **Wall sockets** under **Plugged into** works for what has its power from a switch. Until now nothing happened.
- **Which outlet?** offers only outlets that are free: those with a cord of the racks in them are left out.
- **"Not said who uses this"** stands where nobody has written down who uses a service. Until now it said that nobody
  notices, with a green dot beside everybody who only looks after something. Who looks after what stops is now named as that.
  The client document says "Not said" there too, also in a design without any people, and not 0.
- **The small cards of the sheet say what their services need**, and a page without room for it says at its foot that it is
  left out.
- **Machines that are not in your design come along**, unless you untick them. A list of virtual machines from your
  hypervisor works too.
- **The same table again doubles nothing.** Where it says something else than your design, you see both and decide.
  "Active" in the table is a change too where your design has no status yet.
  A machine that is not known yet is no longer replaced without asking, and what a port is for stays. What the table
  says that NexMap can't read is left out and named, and changes nothing.
- **Gear that waits for power says all it waits for.** Where one planned power strip is not enough, the others are named too.
  "No outlet is left" is said only where none is: gear you plugged in somewhere by hand keeps no second outlet for itself,
  and where a planned strip has room on that feed, it is named. A transfer switch without power says why as well.
- **One cause for services and devices is said once**: "Whether 6 services go on and whether 21 devices are cut off is not
  known", and then why.
- **Where a strip or a UPS may be too much loaded, the devices without watts are named**: "What hangs on pdu-02 may be too
  much for it, as srv-01 has no watts written down."
- **"As far as is known" stands wherever something is open** that the foot of the sheet does not show. The list **Not known**
  names just those that its number counts.
- **The sheet has its texts apart on A4**, and how many it is not known of stands beside the number. A strip of which only
  that can be said has an entry too.
- **The sheet and Rooms go by where a device stands on a floor plan**, as the plan does.
- **A port with a cable into a panel or a wall socket is not called free on the Sheet**, also where nobody has written
  down what is behind it: it says where the cable goes.
- **A power strip on the rail of a rack looks like one** in Lifelines, and no longer like a UPS.
- **Health and the first page of the documentation say what is not known**: services without a machine that Lifelines
  finds, even where a design has only switches or already has a single point of failure, and what is behind wall sockets
  and panels where nobody has written it down (also when everything is planned). There is no score of 100 then where
  services are open.
- **Planned devices count by one rule** in the list of single points of failure: on a switch and on a UPS alike. That
  holds for a planned UPS too that devices in use are already plugged into.

### Racks

- **Move a cable to a port that is in use**, and choose: swap the two, or send the other one to a free port. The free ports
  in its VLAN are on top.
- **NexMap asks when a cable ends up in another VLAN.** Take the VLANs along, choose another port, or say that it is meant to
  change. It counts them all, as with a phone that has a computer behind it, or an access point with several networks. What
  you leave open stays in Suggestions, where one button does it for all, also where the new port names no VLAN.
- **A move warns you** when the new port gives no power to a phone, an access point or a camera, or is slower, if your
  design says so. If it does not, you read that it is not known.
- **A pasted list of gear is taken at its word**: "24-port PoE switch" is the one with PoE, and "UPS 5 kVA" the one of that
  size. Where the library has nothing that fits, you get the nearest, marked as a guess.
  "3 kVA UPS" and "12 disk NAS" are one each.
- **Phones, access points and cameras on a switch without PoE are named**: when you connect them, in Suggestions, in the
  install packet and in the documentation. Where your design does not say whether the switch gives power, you read that it is
  not known. What settles it is a press away: say that the switch gives PoE, say that they have a power supply of their own,
  or take a PoE switch in its place.
- **Replace gear**, such as a switch by a larger one. Its name, place, cables, links, VLANs and notes stay. You see what does
  not fit before anything changes, and one Undo brings the old one back.
- **The link on the diagram goes along with its cable**, to another port and to another switch, and keeps its name and its
  VLANs. Is the new switch not on the diagram yet, the link waits, and **Add rack gear to the diagram** moves it there
  instead of drawing a second one.
- **Cables that were moved in an earlier version are found.** Suggestions names the links on old ports and those to another
  device, and **Settle all** takes them along. Even one named port is checked, and **Any port** stays open.
  Where a cable has two links by now, the list offers to remove one or to join
  them, and does not say that all agree. Until that is done, the sheet, the documentation and the CSV of the links say so.
- **The note of a port, such as "Till 1", goes with its cable**, and is in the list of cables, the install packet, on labels
  and in Find. A cable has a note of its own too.
- **In a port you get that port and the cable in it**, also where the cable of the port above hangs across: for what it says,
  a click, the menu and a drag, in 3D too. Until now a drag from a lower port could do nothing at all. A right-click there
  has the menu of the cable, and the way to its gear.
- **The ends of a chosen cable are easier to take**, and a drag on the middle of a cable says where to take it.
- **The power of a port is read as people write it**, also as 802.3af, at or bt, UPOE, written watts, and "no LLDP" or
  "no 10G" beside "PoE+" denies nothing.
  "802.3at off", "PoE: no, copper" and "0W" give none.
- **"12 bay NAS" in a pasted list is one NAS**, and the size of a UPS that was taken is no longer listed as not used.
- **A pasted offer keeps its watts, bays and ratings**: a UPS gets the output that the line says, as `2,700 W` or
  `2.7 kW`. `16 A` or `24 outlet` is not taken for an amount, and a NAS with 12 bays is marked as a guess.
- **Labels and the amounts to order are no longer cut off** in the lists between the two panels. What matters less gives way.
- **F2 renames the chosen device**, and labels the chosen cable.
- **Racks and cabinets are in the list of materials and the install packet**, and the list says that their rails and screws
  are not counted.
- **The list of materials says what is left to order.** Choose what is there already: nothing, what an earlier version had, or
  what is not planned. The list says how much it takes as there, and why. New gear without a status counts as there, so that
  comes first now, with **Mark as planned** beside it. A version that you name while the list is open can be chosen at once.
- **The install packet says what to bring** as the list of materials does: what is to bring, what of that is in stock, and what is
  there already. Until now it had everything as to bring. Lines of your own, such as cage nuts, are in it too.
- **The parts list in the export window is the list of materials**: all racks, with your stock and what is left to order,
  which is the first column of both now. Choose one rack, and the list says that it is only of that one.
- **The foot of a printed floor plan says how many things are planned.**
- **Paper says what is a guess.** An estimated length has "about" before it in the install packet and on labels, and the
  list of materials says which are estimated. Labels leave out a colour, its stripe and a kind of cable that nobody chose. A
  cabinet on the wall has "height not set" until you type it, on paper and on the screen.
- **Connect ports has the next pair ready**, also with words in the search, and after a phone it is the next phone.
- **Change all on a floor takes what is in a chosen cabinet along**, for the status and the owner, and says for how many.
- **A device without a status says so**: **Not set**, where it said "Active" before. In the documentation, the CSV
  file and the web page its status is empty, and **Colour by status** gives it no colour. It counts as in use everywhere,
  also in the list of materials. The same goes for a service, where you can choose **Not set** too. **Active** in a table
  that you bring in is kept.
- **Lists say what is only assumed of a cable**: the list of cables has `kind_guessed` where its kind goes by its ports, and
  the list of materials says so too. The sheet adds `/tcp` to a port only where somebody has said it.
- **Type your stock, spares and notes** right in the list, and add lines for what the design cannot know, such as cage nuts.
- **It says how many cables have no length yet**, and **Estimate lengths** is right there.
- **Cable in the wall** is one line for each kind, with the length of all runs together.
- **The list of rooms says when a rack stands elsewhere** on the floor plan than in the room that is set for it. Racks and
  **To other rooms** still go by the set room.
- **A run that is lit up says when a length in it is not known.** Until now the sum left that cable out without a word.
- **Number many cables at once** by a pattern such as `{panel}-{port}`. You see every label before it is written, and which
  would be there twice. Cables that have a label keep it, unless you tick them.
- **Estimate many lengths anew** after a clean-up. Lengths that somebody typed are named and stay, unless you tick them.
- **The test of a feed goes by what is in use.** What is planned or out of use is left out, and it says how many. The score,
  the suggestions and **What helps most** go by the same. Loads, watts and weight still count what is planned.
- **A strip that trips takes along what is in it through a transfer switch**, in the test of a feed too. A strip that has
  too much on it already is no longer said to trip because of a feed that nothing hangs on.
- **Choose several cables** in the list or in the racks with Ctrl or Shift, to change or delete them together.
- **Prices, stock and buying notes stay with you.** The handoff package leaves them out unless you switch them on, and a
  copied change log leaves out prices.

### Documentation and Health

- **The first page of the documentation goes by what Lifelines knows too**: services, power, and cables that are only in the
  racks. It names the device that stops the most services. Until now it looked at the links on the diagram alone, and could
  say "No single points of failure found" above a page where a server stops 15 services.
- **The score in Health counts the same**, so there is no 100 beside a device that others stop with. A diagram without links
  has no score, and Health says what Lifelines knows instead.
- **So the score can be lower than in 0.8.0, though your design is the same.** A device that takes services, power or racks
  with it counts now, and was not seen before. Health names it. The score of a rack can fall as well, by 8 or 9 points,
  for each switch without PoE that has to power phones, access points or cameras.
- **Where nothing is joined yet, it says that what fails together is not known.**
- **A switch with one thing on it and nothing else** is no longer among those without a cable on the sheet.
- **The table of rooms has the cables to other rooms and the cables to devices outside the racks in columns of their own.** A
  cabinet with eight phones on it had "Cables out 0". A phone in another room counts in both.

### Whereabouts

- **A room that is only in your list is named before you draw it**: "Copy room (not drawn)", in the search and beside what
  stands there.
- **The height of a rack is in plain words too**: 9U, 0.4 m inside. The list of racks says what a unit is, and cabinets come
  before open frames.
- **Put a switch into a cabinet right on the plan**: choose the rack and **Put something in it**. What waits for a rack in your
  project is on top, then every kind of gear, and **Another** puts in one more.
- **Put all of this room here** keeps things off the walls and leaves room for their names and for that of the room, also on
  a small screen and on paper.
- **Names keep off what is printed on the plan**, such as room numbers, while there is room beside it. In exported floors too.
- **A wall that leans is noticed as you set the scale**, and one button straightens the floor.
- **Rooms say how large they are in the new unit at once** when you change from feet to metres or back.
- **Drawing a room says what to click next**, also after the first corner.
- **It is another floor** is called **This plan shows another floor** now.
- **An empty floor begins as large as the others of its building**, and not always with 20 by 15 m.

### Present

- **Racks are shown with their cables**, and without the score that is for whoever works on them.
- **A diagram that joins nothing comes last**, after the racks and the floors, unless it is the diagram you show. Until now
  a presentation could begin with symbols and no line between them.

### Import

- **Change where devices are in a spreadsheet**: export the list of devices, change its column `place`, and bring it in
  again. You see where each one was and where it goes, and nothing moves unless you tick it.
- **The voice VLAN and the VLANs of a trunk** are read from the configuration of a switch.
- **A trunk is kept when you paste a switch in two parts**, first its neighbours and then its configuration. Where there is
  no link at a trunk port yet, NexMap says that this was left out, and when to paste it again.
- **Cables that get another length are named** after the ports of a switch were put in order, also those whose length you
  typed.
- **A second paste while the first is still open** says what to do. It did nothing and said nothing.
- **An import is said once.** After a table of services two notes said the same, on top of the drawing. And what was just
  imported or saved makes room as soon as you ask what stops, in Lifelines, on the diagram and in the racks.
- **Choose the sheet** of a workbook, or a second table further down on it. A cell that spans several rows counts for each.

### And more

- **Undo and Redo say what they took back or put back**, such as "Taken back: Connect ports".
- **Devices that have a cable and no link on the diagram are one finding**, with what draws them all, and no longer one each.
- **Exports find more passwords, PINs and sign-ins in device notes in several languages.** A word such as password,
  PIN or network key counts for the whole sentence after it, and field names, barcodes and questions stay. This helps
  in the device CSV, typed list, sheet, HTML documentation and handoff package.
- **A trunk is no longer said to have no VLANs** when one of its ports names them, as after you paste what a switch prints.
- **The project you had open is there again after an update**, on the same page unless it has a password. This works
  from the next update on, as it is the version you update from that has to remember it.
- **A NexMap window that was left open during an update says that it is the old version**, and that it is best closed. This
  too begins with the next update. Such a window, also one of 0.8.0, never writes over what a newer one has saved unless you
  say so, and then the other design is kept in the history.
- **NexMap tells you when the first device of a new site is in use**, as Lifelines then answers for that, and no longer for
  the finished job.
- **Give a VLAN another number**, and NexMap says what still uses the old one: "3 links and 2 ports still use 20". **Take
  them along** changes links, ports, Wi-Fi networks and subnets in one step. **Leave them** keeps them as they are. Until
  now they stayed behind without a word. Ranges keep the VLANs they had, however they are written, and a text that can't be
  read for certain is left alone and named, including wider ranges of a known VLAN. The number of a port, a rack, a
  speed, a unit or a circuit beside it stays.
- **A range of VLANs on a link may be written as people do**: "20-22", "20 - 22", "20 to 22".
- **Gear you add to a design that is all planned is planned too**, and NexMap says so once. Until now it counted as in use,
  and Lifelines answered for that one thing alone. What you read from your devices stays in use, as it is there.
- **A phone that you connect to a patch panel is not on the network yet**, and NexMap says which panel port to join to the
  switch next. A panel port with a patch in front says that its back is free for the phone. That gear got its usual ports is
  said once for each kind.
- **A cable to a phone in another room counts as one that leaves the room**, under **To other rooms** and in the list **Between
  rooms**, and the list of cables names the room of the phone. Until now only cables from rack to rack did.
- **A safe copy says when the last one had the floor plans** and this one does not, and what a floor without rooms shows.
- **The interactive page finds ports in its drawing too**, and not only on its sheet.
- **A power strip or a transfer switch can be added anywhere**, on the diagram and on a floor too: search for "strip", "PDU"
  or "transfer". Both have a picture of their own there, and not that of a UPS. A table with "Power strip" as the type is
  read as one, and a safe copy calls it so.
- **Colours by site and location, and Tidy by site**, go by where a device stands on a floor plan, as the lists do.
- **Export from Lifelines with nothing in it** opens on the diagram. It showed a page that was not in the list.
- **The lists of links and power cords** no longer warn of passwords in notes, as they have none.
- **Of two passwords in lines that ran together, the second is found more often too**, in exports and safe copies.
- **Tab leaves the parts list, the design as text and the planner for networks**, as it leaves notes.
- **Tab brings the next field in Racks into sight** when it is below the edge.
- **Esc gives a field in Racks its old value back.** Until now it kept what was typed. A note of several lines stays as
  typed. Esc in the name of a task no longer closes the whole panel.
- **A number that cannot be leaves the old one**: whoever typed 5000 for a VLAN was left with 500. The end of a warranty in
  Racks has to be a day there is.
- **F2 with several things chosen** on the diagram no longer opens the name of one of them, which may be out of sight.
- **Without names, a picture on your drawing is plain pixels** of what is seen in it, in every file that has the drawing. An
  SVG had its hidden words and the names of its layers in there too. The project file in a handoff package has it as it is.
- **Names that you switch off for an export stay off** for this project until you close NexMap, and the window says so. Before,
  the next file had them again.
- **A safe copy knows more ordinary gear**, such as FortiGate 60F, C9300-24P, ThinkPad T14, and printers of HP and cameras of
  Axis, so there is less to look through.
- **On KDE, closing the question for your password** in an update says that nothing was changed, as elsewhere on Linux.
- **What there is to know about a saved file is all there to read.** It was cut off after a few lines, in the middle of a
  word. Search with Ctrl+K finds the handoff package too.
- **A safe copy keeps the outlets of a power strip**, such as C13-1, so that cords, loads and the score are as in yours.
- **A safe copy warns of more in the words about your gear**: names of your devices, racks and places, and circuit numbers
  by their right name. It says that names of ports that say more than which one it is become "port 3".
- **The export window says which column of the list of devices holds**: `place`, and not the older words in `location`.
- **An exported floor says the scale it still has from the last time.** That a photo may be off is easier to read on paper.
- **A project you have clicked has an Open button** right where it is, besides the one at the bottom.
- **Gear that is cabled in a rack and has no link on the diagram** has a button in its details that draws it.
- **A new project says "Nothing to save yet"** until there is something in it, and no longer "Saved".
- **After an import, NexMap says that the zones round your places are on the diagram.**

## 0.8.0

Where everything stands: your floor plans, with your devices and racks on them.

### Whereabouts

- **Whereabouts shows where everything stands.** It is the fourth side of a project, in the bar at the very top. Add
  the plan of a floor, or begin an empty one. Draw its rooms with their lengths beside them, and say which rooms they are.
  Then drag your devices and racks from **Not placed yet** to where they are, or put all of a room there at once.
  Whoever does not want it switches it off in the settings, and loses nothing.
- **Floor plans come from a PDF or a picture**: choose the page, and click two points to say how large it is, or take the
  scale the page names, or that of another page of the same file. Straighten a crooked scan, keep only a part of the
  page, and choose how strongly it shows. When the plan is drawn anew, replace it, and everything on it stays where it is. If
  the new one has another shape, line it up, keep the old one, or do it later: the floor is marked until then.
- **Rename floors, devices and racks where their names are**, with a double-click or F2, and put floors in order by
  dragging or with Alt+Up and Alt+Down.
- **Add devices right on the plan**: double-click where one stands, or press A, and choose what it is. Access points,
  cameras, printers and phones are on top, and several of a kind go down one after the other. Each is on the diagram too.
  A rack asks how high it is, and is in Racks as well.
- **The rooms of your list are the rooms you draw.** If you imported devices with their rooms, choose the name of a room as
  you draw it, and all that belongs there does. What stood there before is written into the room in the same step.
  A room that the list calls by its building and floor too gets only its own name under them.
- **Search all floors at once** for a device, a rack, a room or somebody, by name, address or serial number. Enter goes
  there. What is not placed yet is found too, and a chosen device says what it is joined to, such as "Switch 1 port 7",
  also over a patch panel, and a switch names what is at the other end. A click goes there, and **Back to** returns.
  If no cable is known yet, **Connect it to a port** begins one and shows the racks, where you click its port.
- **Show in Whereabouts** leads from a device, a rack, a room or Lifelines to where it stands, and **Back to** returns
  to where you were, after every link from one side to another.
- **Work on many things at once**: drag a frame round them with Shift held, go from one to the next with Tab and keep
  them with Enter, or take all of a floor or a room with Ctrl+A. Then line them up, space them
  evenly, turn them, take them off the plan, or change their status, room or owner together.
- **Take a floor with you as a PDF, PNG or SVG**, with a scale bar, the day and a legend that counts what is there. A PDF
  has a page for each floor, and so has the handoff package. **Present** shows the floors too.
- **A floor for the electrician**: choose **Only access points and cameras**, or any other kinds, and the file, its legend
  and its counts have only those. **Without cameras** is there too, and each kind and the racks have a switch. A floor
  that has none of it gets no page. The next export begins with the same, says how many things are left out, and has
  one click for everything.
- **A floor to a round scale**, such as 1:50 or 1:100, if it fits on the paper. Names that have no room beside their thing
  stand a little away with a line to it, and if one fits nowhere, the window says whose. The next export has the same scale.
- **A floor drawn over a photo says so on paper**: beside the scale bar it says that lengths are off if the photo was
  taken at a slant.
- **A safe copy leaves floor plans out** unless you want them in it, and their pictures unless you want those too. Then
  what a floor shows goes along as a picture made anew, without what is covered or hidden on the page, and the window
  shows it as it goes out. **Throw the rest away** takes what lies outside the part from your own project.
- **Draw, measure and set a scale without a mouse**: on a floor, the arrow keys move a cross and Enter sets a point.
- **A floor plan can be your first project**: the questions of the first start offer one too.
- **Take the tour** has one for the floors, on a small sample, and **Small office** among the ready-made designs has a floor
  with its plan.
- **Older versions keep your floors.** NexMap 0.3.0 to 0.7.4 open a project that has some, say that a newer version saved
  it, do not show them, and leave them in the file. A project without floors is saved as before.

### Lifelines: what stops

Some answers to "What stops if…?" in 0.7.3 were wrong. If you rely on yours, ask again.

These were wrong, and are right now:

- **Devices that only lose the internet** were called cut off, although they still reached each other. Now they are
  **Without internet**, and **Cut off** is only what has also lost most of the others.
- **When the network falls into parts**, only the smaller part was told of, as cut off. Now NexMap says into how many parts it
  falls, how large they are, and which devices are in each.
- **When the only router fails and no internet line is drawn**, everything behind it was called cut off. Now it says that
  these devices no longer reach a router, and that nobody can know what that means for the internet.
- **Devices and cords that are only planned** counted as if they were there already, so a second switch that you had not
  bought yet kept everything going. Now they keep nothing going, and are not counted as stopping either. NexMap says how
  many it has not counted, and Health, which does count them, says that beside its numbers. If no device of yours is in use yet, the whole design is a plan, and the answer is for the
  finished job. NexMap says that too.
- **The Sheet could say "Nothing stops. Everything has the other feed." when the strip on the other feed was only planned**,
  or out of use. It was wrong: what hung on the first feed would have stopped. Now such a strip is no other feed, and
  what is plugged into it is not said to have power.
- **The Sheet's sentence about a feed** left out gear outside the racks, devices that have their
  power from a switch, and what is written down as plugged into one strip only. Now it is the Plan's own answer to the
  failure of all that gives this feed. In the sample office, 10 devices go dark with feed A, not 7, as a camera, a phone
  and an access point have their power from a switch there. Where a strip may get too
  much to carry and nobody has written down the watts, it says that this is not known, where it said that nothing stops.
- **At the foot of the Sheet, what is not known is counted too**, for a single device, a pair and a rack as for a feed:
  "3 stop, 1 not known", with the reason. The Plan, its list and the bar above it have the same number. On paper it said "3 stop" alone, which sounded surer than it was. An entry that
  is named after one device now gives the same answer when you press it as the Plan gives for that device.
- **Cords that nobody has drawn yet** could be taken to be in a strip that is only planned, although one in use stood
  beside it, and a planned server could take the last outlet from one that runs. Now what is in use comes first, and only goes into what is in use.
- **Gear in a rack that has no power now** is named with the true reason: that its power strip is only planned or out of
  use, that no strip is on its feed, or that no outlet is left. The Sheet also says how many devices are out of use and
  not counted.
- **The order after a power cut** could say of a service that it is on a server that is only planned, in its column "On".
- **A service whose needs have no machine yet** was said to go on, whatever failed. Now it says that this is not known.
- **A UPS without a size** got one that NexMap had guessed, and showed minutes that nobody had measured. Now it says that the
  time is not known. If one battery is known and another is not, it names both.
- **A device whose watts are not written down** counted as drawing nothing, so a battery seemed to last longer than it does.
  Now NexMap says "at most", or that the time is not known.
- **A UPS or a power strip that gets too much to carry** when another one fails went on in the answer. Now it gives out, and
  what hangs on it stops.
- **A cloud and all else that stands at a provider** was counted among your devices that are cut off. Now it is not, and
  NexMap says which services run there and are out of reach.
- **Cables that are only in the racks** were left out when it said who is cut off. Now they count. Health still goes by the
  diagram, and says so beside its number if your racks have more.
- **Health and the stress test counted what stands at a provider**, such as a managed database or a cloud subnet, as cut off
  when something of yours failed. It runs on there, so now they count as Lifelines does, and say "3 more at a provider are
  not counted" where some lose their path too. The score of a design with such things can change: the ready-made
  **Office and cloud** goes from 62 to 67.
- **A modem behind the internet line** could keep everything online in the stress test when the line failed, and Health
  counted on it too, where another box stood between the two. Now a modem and an ONT are gear like any other where a
  line is drawn, in all three alike. A second line counts once you draw it.
- **A satellite terminal or a cellular router beside the line** did not help in Lifelines, and did in the stress test.
  Now it is a second way out in both, and in Health, unless the line comes through it. The answer and every list say
  that the line behind it is not drawn, and that NexMap takes it that it works. The score of a design with such boxes
  can change. None of the ready-made ones does.
- **Two sites with a VPN between them**: when the line of one fails, NexMap still takes it that the VPN works, and now
  it says so, and that a VPN needs the internet line at both ends.
- **The order after a power cut** also did not say that some services need each other all round if one of them had gone on.

And this is new:

- **Not known** is an answer of its own. It names what is missing, such as a cable, a machine or a number of watts, and leads
  to the place where you fill it in. What a device draws can now be written down in Lifelines too.
- **The Plan, the Sheet, Rooms and what you print give the same answer.**
- **Large designs answer quickly.** The list of what carries the most takes about a second for 5,000 devices, does not hold up
  your work, and an export can be stopped while it is made.
- **A need stays when what filled it is deleted.** It went without a word before, unless its kind was known, and after that
  nothing depended on it. Now it says "Licence server (gone)", with **Choose another** and **It no longer needs it**.
- **A machine keeps its other cords when you plug one in elsewhere.** One that was on a UPS and in the wall was on the new
  one alone afterwards. Now each cord has its own line in the panel, and **Another cord** adds one.

### Changed

- **Skip at the first start** takes you to your library, and leaves no sample project in your folder.
- The first time you save a project, NexMap says where its file is, with a button that shows it.
- A tour that runs on a sample says so.
- If you add a device by typing, short names are found first: "ap" is an access point, not an API gateway.

### Fixed

- **Racks could take the line breaks out of your notes.** In 0.7.x too, opening Racks and saving was enough: the line
  breaks in the note of the device, rack or room that was chosen were gone from the file, and its lines ran into
  each other. Now nothing is saved that you did not change, in Racks and everywhere else, and notes in Racks have several
  lines. Tab goes from a note to the next field, on the diagram too, and no longer writes spaces into it. **Line breaks that are already lost do not come back.** If you had notes of several lines, look through them, above
  all before you share a file or an export: two lines that ran together can hide a password.
- **A line that looks like a password is found after a lost line break too**, such as "Old onepw: …" or
  "Sparesnmp-server community …". Exports and safe copies leave it out unless you keep it. Not every one can be
  recognised, a PIN without a colon for one, so look a file over before you share it.
- **On floors, a power strip is called a power strip** and a transfer switch a transfer switch, no longer a UPS: in the
  list at the left, the search, and the legend on paper. The rooms of a floor read "4 rooms, 149 m²".
- **The test of a feed in the racks counts what is planned or out of use as if it were in use**, so it could say that
  nothing loses power because of a strip that is not there yet. It still counts them, and now says how many right beside
  the answer, in 2D, in 3D, in the details of a device, and above the power strips in the install packet. Lifelines leaves them out.
- **The documentation, the interactive page and the inventory all say the same of where a device is**: where it stands on
  a floor plan, or else the place you set. The words you typed or imported are there only where neither is known. Until
  now the files always said the words, also after you had set a room. If you moved something and did not set its new
  room, they say both: "Open office, written down for Copy room". What is in a rack is where its rack is. The list of
  devices has the place in a column of its own at the end, `place`, and `location` still has the words.
- **The list of links in a PDF without names says "VLAN A"**, as the legend does.
- **A new address or name in a safe copy is never one that your project has**, not even by chance. The endings of
  IPv6 addresses are shuffled within each range, and the window says how many things on hidden layers are in the copy.
- **A floor saved as a PDF or SVG has its page as a picture of what you see**, so what is covered or hidden on the page is
  not in the file, and neither are the colours under clear parts. The same goes for the PDF of the floors in a
  handoff package. The project file beside it keeps its pages.
- **Cable lengths go by where the port is.** They were taken from the lowest unit of each device, so a cord to the top of a
  tall power strip came out far too short, and one to the outlet beside it too long. The way is now measured from port to
  port, as the cable is drawn in 3D, plus slack, so the length of a new cable can differ from that of one like it that you
  drew before. Lengths that a design has already stay as they are, those that were estimated too: empty the ones you want
  estimated anew. Moving an end estimates it again, unless you typed the length.
- **A rack that moves to another room takes no wrong lengths along.** Estimated lengths go when their cables come to run
  between rooms. Where the racks had been put in another order since, some stayed, such as 3 m to a rack that is now in
  another room. Now all of them go, on whatever way: in Racks, on the floor, in the list of places, or with a whole row.
  One line says how many, and undo brings them back. Lengths you typed stay: a project now holds
  which ones NexMap estimated. For cables from before it has to tell by the length itself, so one that you typed goes too
  if it is just what NexMap would have estimated in that room. If you moved racks to other rooms before, look at the cables **Between rooms** once.
- **What you switch off in the export window is not in the file.** An interactive page without **Addresses** still told them
  when you clicked a device, as the guide said and the window did not. Now none is in the file. Switching **Names and
  labels** off still switches **Addresses** off with it. You can now switch them on again for this one file. If you
  want a clean picture that tells names to whoever clicks, switch **Names when clicked** on. That too is for this one
  file, and NexMap does not remember it. If you export only a part, links and rules no longer name things outside it.
  If you sent somebody an interactive page without addresses before, they are in that file.
- **The Sheet in a handoff package without addresses** could still show one that somebody had written in a role. If you sent
  somebody such a file from an older version, it is in it. **Rack-only gear** leaves such gear off the diagram of a package
  now, as it says.
- **A safe copy can leave out kinds of things**, cameras with one click. They are gone from the diagram, the racks, the
  cables and the floors, and the window says how many. As long as cameras are in it, it says that too. It also changes the last number of each address now, which stayed
  before (in a small range one can still come out the same), and lists the notes that it leaves out. The next copy of the
  same project leaves out the same kinds, and says so.
- **The handoff package and the documentation say what goes along**: your notes, how many cameras, and the floor plans.
  **Make a safe copy instead** is beside it.
- **Every file you export leaves out lines that look like passwords**: the handoff package with all that is in it, the
  lists for a spreadsheet, the documentation, the interactive page, the Sheet, the install packet, the drawings and the
  typed list. The export window says which, and **Keep them in this export** keeps them. Your project stays as it is.
  If you sent somebody a package or a list before, look whether it held one, and change that password.
- **The ports of a switch that you paste stand in the order of their numbers**, whatever the output names first. With
  neighbours in it, the ports that lead to them came first, so the picture had them in the wrong holes. Each unit of a
  stack has its uplinks after its copper. Cables and links were always at the right port by name, only the place drawn
  was wrong, and with it the estimated length. For a switch that you have already, paste its output again: **Order of the
  ports** puts them right if you tick it, and no cable changes its port. The lengths that NexMap estimated are estimated
  anew. Those you typed stay, and NexMap says how many to look at.
- **The parts list leaves less out, and names what it lists.** Power cords that are planned and not drawn yet have lines of
  their own. Gear has a name that can be ordered, such as "Cable manager (1U)" and "48-port PoE switch, 4 uplinks", where
  it said "Node" and "Switch", and two different things are never in one line. The provider is no part any more. Links on
  the diagram without a cable are not counted, and the list says how many there are. The cord from a power strip to its UPS
  or the wall is not counted either until you draw it, and the lists say for how many strips. A project without racks has
  the list too.
- **A list of one rack or room says how much is not in it**, and **Include everything** takes all of the project. The file
  name of the devices, ports and links says which rack it is, and "Parts" in the install packet says it as well.
- **A direct-attach cable that gets too long for one says that it is an active optical cable now**, when it happens and in
  the lists. A kind that you import stays what the list said.
- **The install packet has each power cord in one list**, so it is ticked once, with its label and length there. "Cables"
  tells those between gear in racks from those to things outside the racks.
- **Small things that were not so**: things on a wall take 0U in a rack, the documentation is called as-built only when no
  device is planned any more, a UPS without a feed or a rating is among the power strips and says what is missing, and a
  weight is rounded in the same way everywhere.
- **A switch that is on means the same everywhere in the export window**: it is in the file. For lines that look like
  passwords it was the other way round, and says **Keep them in this export** now.
- **A cable can go from a rack to something outside it**, such as a phone or a camera: the cable tool finds it by name,
  and its details in Racks have **Connect it to a port**. They told you to put it in a slot before, from a list where it
  never was. The lists and Lifelines know such a cable, but no line is drawn to it in the rack.
- **A line on the diagram that ends at a patch panel is followed to the switch**, in the details of a port and of a
  link, and in the documentation. A port that something has already says "in use", and NexMap says what has it.
- **A patch panel is wired front to back from the start.** If you joined a phone to a panel port with its patch in front,
  NexMap said that it "already has a cable". Now a cable from a phone, a camera or anything else outside the racks goes to
  the back of the port, where the cables from the rooms end, whether the front has its patch yet or not. **Put it in
  front** is in the message for whoever wants that. A port that looks free, and has a room's cable at the back, says so
  under the pointer while you hold such a cable. Between gear in racks a cable goes to the side you choose, and to the
  other one when that is taken. Cables that you have stay where they are. Panels that you have stay as they are: **Wire all
  24 front to back** is beside their ports, and in the message when a cable needs it. A port and its back count as one
  port. A run that stops at a panel says why, and the same at both of its ends.
- **A patch panel can be seen from behind**, with each rear port behind its front one, also in 3D and in what you export.
  Rear ports were set out from the left before, so the estimated length of a new cable to one can differ a little.
- **Add rack gear to the diagram** and **Put on the diagram** join a switch to a patch panel that is on the diagram, where
  its cable ends at that panel. **Drawn against patched** counts such a link as patched.
- **Connect** in the line "Next" stays where it is while messages come and go, so you can press it again and again. So does
  the one in the window **Connect ports**, which jumped after each cable on a small screen.
- **Ports and parts** of a phone or a camera is a plain box, without the ears of a rack unit and without parts that such
  a device cannot have. Its examples for hardware are gone too. A card terminal is no longer listed as a till.
- **A camera that is on the diagram and also cabled is no longer missing from the diagram.** NexMap listed its cable as a
  run that the diagram does not show, and offered to draw a second line beside the first. The same goes for PCs, phones
  and anything else outside the racks, and for a run that is drawn from patch panel to patch panel.
- A phone or a camera with a cable was listed as a fault for being in no rack, and lowered the score. Now it does neither.
- The next power cord goes to the nearest free outlet that fits, for the second input of a transfer switch too, and it is
  the one that the plan and the lists name. The list of power cords names it as well, as "not plugged in".
- **Import a spreadsheet** takes a column such as "Used by", "User", "Assigned to" or "Person" for the owner. It says at
  the top and at the bottom which columns are not used, and before the import how many zones it will draw round sites.
- **Import a spreadsheet** finds more columns by itself: "Mgmt address", "Management address", "IP-Adresse", "Service tag",
  "Checked out to" and the usual ones in lists from NetBox, Snipe-IT, GLPI and PRTG. What it does not know is named, and
  you can match it by hand. The address for management comes before any other, and a street is no longer taken for one.
- Names to sign in with stay out of the owner: a user beside "Password", "Pass" or "Login", and "admin / …" with a
  password behind it.
- A list with "Name", "Hostname" and "Model" is read as devices, and no longer as ports.
- **Import a spreadsheet** knows the words that **Paste a parts list** knows, such as "Core switch".
- A "Tablet" in an import, in NexText or in the list of Lifelines is a tablet, so "every tablet" finds it, and
  "every smartphone" does not.
- An import lists what it leaves out apart from what it adds with a remark, both in the order of the sheet.
- The test of a feed counts a transfer switch among the units that stay up, as it did among those that lose power.
  One that trips counts as well. The score does not rise by it.
- **The score of some racks falls, by up to 10 points.** Where a strip or a transfer switch trips, gear on one feed was
  hidden behind that, so a rack could score better because something in it trips. The score and the suggestions see such
  gear now.
- **The score of a rack with cables to phones, cameras or access points in the rooms rises**, for many racks by up to 25
  points. They count neither as faults nor as weak points of the rack any more. Nor does a cable without a length where
  NexMap cannot estimate it, such as one to a phone or to another room. It told you to put the phone in a rack for that.
- **What is on a hidden layer is in no drawing**, as the preview shows it. The interactive page and the lists of a PDF
  could still name such things. **Things on hidden layers** puts them in, and says how many there are. The Sheet and
  Lifelines are about everything there is, so such things are in them, and now the window says how many.
- **Include takes any room, floor or site**, with everything in it: devices that stand there or in a rack there, and what
  is in the rooms of a floor. Before, it took only rooms with racks, and only what is in these.
- **Lists say which columns they have.** The preview shows the first ones, and the file had more, such as owners and serial
  numbers. **Columns** names all of them, and leaves out owners, serial numbers, prices or notes if you want. NexMap
  remembers that.
- **The export window lists what is really in the handoff package**, such as no Sheet where names are off.
- A search for a device to add ranks by what people mean: "cabinet", "enclosure" and "comms cabinet" find a rack first,
  and "card reader" a card terminal. A new one is named by what you chose, so a card terminal is not called "Till".
- Long names of ports are written out in the interactive page, and its search keeps a card in one piece. The overview of a
  PDF shows the whole name of a place. Without names, the name of a zone is not drawn where **Names when clicked** is on.
- Undoing **Add rack gear to the diagram** clears the selection and goes back to what you saw before.
- The guide says how to start NexMap from the `.tar.gz`, and that a rule about workstations stands beside one about PCs.
- **A file dropped right after a key was pressed** is taken now. Before, nothing happened until the pointer had moved.
- **Type in what there is does what it says.** A device under a UPS is plugged into it, and no longer joined to it with a
  cable or left on a wall socket. "Mail gateway: mail server" under a server runs there. A name of the list goes before
  a word with a meaning, so "needs DHCP" needs your DHCP. A need that you type again takes the place of the old one: "Was:
  DNS. Now: DNS or DC02", with **Add instead** beside it.
- **The typed list gives back what it was made of**: two things of one name, what only helps ("works better with cache"),
  some of several ("needs 2 of a, b, c"), a service on a UPS, and names with odd characters. Such things came back
  changed, or not at all. Of two services of one name, NexMap says which one is meant, and "Postgres on den" names it.
- **Paste a Compose file** keeps the database of each stack and the proxy of each server apart. A second `db` was taken for
  the first one, "There already", and what needs it pointed there. The names of project and container now stay with a
  service, in its details, and without names in an export they are in no file. Where NexMap cannot know, you tick it. It
  also says what it does not take from a file: a second part after `---`, `volumes_from`, the network of another
  container, a name given twice, and a port or a version that is another one in your design.
- **The Sheet leaves no machine out and cuts no sentence short.** On a design of several pages, a virtual machine that
  runs something was missing from its host on the first page. What a power cut does to a UPS is said to the end, and a
  page with little on it is no longer blown up.
- The notice that the file as it was before is kept beside your project can be closed with **OK**, and so can the one about
  a web project that was left out. The cross to close them showed only with the pointer on it.
- In Lifelines, the name of what you drag from the list is beside the pointer. It could be far from it.
- The buttons of the first start can be read on a computer that is set to light. **Skip** was black on black there.
- After a click on the tab of a rack or a room, Ctrl+V and all other keys work at once. Before, one had to click the
  drawing first.
- **Lifelines: names in Arabic and Hebrew stand right on the Sheet.** Lines with several names, or with some in English, were
  jumbled, and names were cut though there was room.
- **Rooms: the names of services cover less.** On a small screen, twelve of them could lie over the furniture and the UPS. They
  now go where there is room.
- A card terminal is called one in Lifelines, and is no longer counted among the tills.

## 0.7.4

### Fixed

- **A safe copy replaces an address that is the name of a port too**, or that stands at the end of a cable, such as
  "lan 10.0.0.1". A hardware address there goes, and so does anything in the VLAN field of a cable that is no list of VLANs.
- **A safe copy keeps only makers and models that NexMap knows**, and lists the others, so that you choose which may be
  seen. Anything can be written there, such as "NAS (Anna)". Parts that are built in go the same way.
- **A PDF with a page for each place lists links without names** if **Names and labels** is off. It says "Switch 3" and
  "Site A", and "port" for a port that is not called something ordinary, such as Gi1/0/3. Until now it named the devices
  and the places.
- **An interactive page tells no names, ports or addresses on a click** if **Names and labels** is off. It says "Switch 3".
  Until now a click told them all. Declared rules are left out of both files then, as rules name things.
- **A rack drawing without Names says none**: "Rack 1" and "Room A" for racks and places, and "Switch 3" in the list of
  cables between rooms. Until now it still named racks, places, the project and the labels of cables, and the PDF listed
  devices and ports. Title blocks, legends, who drew it and the names of built-in parts are left out too.
- **A diagram without Names and labels says none in its legend, title block or file name.** **Colour by** says "VLAN A",
  "Subnet A", "Site A" and "Maker A". Until now it named VLANs, ranges, places with their codes, and makers. A blueprint
  names neither the project nor who drew it, an SVG has another title, and title blocks that NexMap made are left out. What
  you wrote on the drawing yourself stays: notes and zone names. The ids that an SVG and an interactive page tell things
  apart by are only numbers then. Until now the id of a zone that **Tidy by site** drew could hold the name of a place.
- **A handoff package without Names and labels** has the rack drawing and the plan of what runs without names too. The
  lists, the documents and the project file have them either way, and the export window now says so.
- **A safe copy no longer keeps one of your ranges by chance.** Of 256 copies of a design with one range in 192.168, about
  one had it unchanged. NexMap now draws again until none is left. With more than about twenty ranges there, one can
  still be.

## 0.7.3

Small things that the last tests of 0.7.2 found.

- **A power cord that is not drawn yet has the same outlet everywhere**: in the details, in the lists, in what you export,
  and in the cable tool. The outlet planned for it can be another one than in 0.7.2, as a cord now goes to an outlet of its
  own size where a strip has several, so print a list of power cords again if yours says **planned**; cords you drew
  stay where they are, and so do their labels.
- **You see the gear in 3D from high at a corner too.** With the sides on, roofs, sides and bases fade when together they
  would fill the picture. After a turn close by, the camera comes back to where you were.
- **Import a spreadsheet** understands a list of parts: **Item** is the name and **Qty** says how many devices a row adds.
  A quantity that is no whole number, such as 1.5, adds one, and the row says so.

### Fixed

- A rule about "every desktop" said that the design has none, though there was one. Rules now know a type by every name
  that NexMap shows for it, and by the usual other ones, such as "PCs", "phones" and "access points", without quotes.
  "Every device" is about all of them. So a rule you have can now find something to fix that it passed over.
- "No free outlet" is only said where there is a strip. A feed without one says "No strip on feed B".
- A power supply without an outlet no longer says that the other one carries on if it fails. It says that it gives no power
  until it is plugged in.
- The inputs of a transfer switch have a planned outlet while their cords are not drawn, and the lists name it. With one
  input drawn, it says in red that it goes down with that feed.
- A transfer switch that finds no outlet on a strip says "no free outlet", as other gear does, and counts so in the
  score, in the test of a feed and in the lists. Gear in it goes down with the feed that is left.
- Gear is planned into a transfer switch with only one live input last, and such a switch counts in the score and in the
  test of a feed, so some scores fall.
- The next power cord that is offered no longer takes an outlet where other gear is planned. If no outlet is free for
  it, that is said instead.
- The note after an import, a paste, a parts list or a patch counts what the design has gained, and not what was planned.
- "1 device on one power feed" names its rack where there are several.
- **Paste a parts list** says "Not used: X" for a lone X, beside an item or before it. It said nothing.
- "strip" finds the upright power strips in the library of the racks.
- **Why** on the last rule of the list opens where you see it.
- An import that you undo takes its note along, which still said what was imported. So does **Put on the diagram**.
- A rule that you have under another name is no longer passed over in silence. NexMap says that it is there already, and
  as which.
- Adding the gear of the racks to a diagram you had not opened yet shows it. The diagram opened very small, on an empty
  place.
- "Row 7" in the notes of an import is row 7 of your sheet, with the headings and blank rows counted.
- From the empty racks of a project with only a diagram, or with nothing in it yet, Esc and the title bar lead back to
  the diagram.
- Cells pasted in a field of one line keep a space between them. The tab was not to be seen.

## 0.7.2

What NexMap says about your design is now the same everywhere, and true.

- **Racks tell the truth about power, so scores can change.** Gear without power now weighs more than anything a
  failure could do. Before, a rack with full strips could still score 95. Taking a power
  strip or a cord away no longer counts as an improvement. The score rises only where that solves something: an
  overloaded strip is gone, or gear without an outlet gets the one that is free now.
- **Paste a parts list** takes the quantities of rows from a spreadsheet, also when the item comes first: with a tab,
  a semicolon, a colon or a comma between them, and with names in quotes.
- **The cable tool draws power cords too.** Drag from a transfer switch or a strip to a server, or the other way. It
  said "no free port".

### Power in the racks

- **A rack without a power strip has no score**, and says "Not weighed yet". It said "No risks" and 100. The test of a
  feed and **What helps most?** say as well that nobody can know what goes on there until it has a
  strip, also of gear with a single cord.
- **A cord you pull is missed.** It stays on its feed in the count, and the rack says how many of its power cords are
  not drawn. Gear with both cords on one feed counts as that, whatever its setting says, and pulling a cord does not
  change the setting. Each power supply says whether its cord is drawn, or where it counts as plugged in. Where one feed
  has no cord yet and the other has, the rack says so under its score.
- **A transfer switch keeps gear with one power supply on.** It counted as a strip on one feed. Now the feed test, the
  score, the lists, the rooms and **What helps most?** know its two inputs, also through a UPS or a strip plugged into
  it. A second input that is not plugged in is said, and so is gear that found no outlet
  in it. New ones from the library have both inlets on the back, and each says that the other carries on.
- **What hangs on a transfer switch counts on the strip that feeds it**, so an overloaded strip is seen.
- **After the first power cord of a device, the next one is offered on the other feed**, and no longer in the same strip.
  If the rack has no outlet on the other feed, no second cord is offered.
- **On gear set to A and B, a cord that is not drawn yet counts on the feed that the drawn ones do not use**, where the
  cable tool offers it too. With only PSU 1 drawn, and that to feed B, the details said "all its cords are on feed B" and
  the score fell. If the rack has no outlet on the other feed, the supply says so.
- **A UPS with outlets is a source of power for its rack**, once you say which feed it carries. Small racks with a UPS and
  no strip, as in the "Home lab", now have a score. They said "no power strip is in this rack", while Lifelines had the
  same gear on the UPS.
- **A strip in a transfer switch no longer counts its load twice** while its own cord is not drawn.
- **A transfer switch on which only one inlet is drawn** says that it stands for both. It said "The other input carries on"
  beside "no spare".
- **Gear in a transfer switch no longer counts as uneven feeds**, which **Balance feeds** could not even out.
- **Units are counted as units, and cords as cords.** Two servers with two cords each were "4 units" that need a cord. A
  server with both its cords on one feed is no longer called single-corded.
- **A suggestion for several racks says how many they are**, so its number is not held against that of the rack beside
  it.
- **The diagram says when gear in a rack has no power**, and shows you where. It said "All clear" and "Nothing needs
  attention" before.
- **Rooms says when gear has no power yet**, and draws it as off, with the services on it. It said "Everything works".
- **The plan and the sheet know it too.** They no longer say that such gear runs, lasts for minutes on a battery, or
  stops when something else does. The plan shows it as off and says why, and the sheet names it at its foot.
- **The sheet says what one feed or one strip takes with it**, also where there is no other. It said "Nothing here takes
  much else with it", or that no device takes anything else with it, where a strip or a UPS took just one.
- **Pull one of two plugs in Rooms, and it says that there is a second power supply.** It said "Nothing has stopped
  yet." Click again for the second plug, and the first one stays out. After lightning, as many devices wake up as went dark.
- **The lists of power cords say which are drawn and which are planned**, on the screen, in the PDF and in the file. The
  cords of transfer switches, UPS units and strips are in them as well.
- **A power strip and a transfer switch are called that** in the parts list, the report and the sheet. They were counted
  as UPS. A power cord has one name, "C14 to C13", whichever end you drew first.
- **The sheet says that a feed can fail without harm only where the racks say so too.**
- **A rack says when some of its gear is not in its power**, because nothing says what that gear draws.

### What helps most, and backups

- **What helps most?** starts with the power strip for gear that has no power today, also when that
  gear is the way to the internet. It only sent you to the suggestions of the rack.
- **At home nobody is offered a second router.** The panel beside the drawing had a button for it, while **What helps
  most?** said that it rarely pays.
- **No backup is offered where it would back nothing up**, such as for a switch with only PCs on it, also when that
  switch hangs on two others. The buttons, the tasks and **What helps most?** go by the same rule.
- **What helps most?** no longer offers a second switch that makes another failure worse, which could happen in a
  small design without a way out.
- **A preview of What helps most? ends when you change to the details.** Gear you dropped then did not turn the rack
  to the rear.
- **Weak points alike are in the order of their names**, and stay in it.

### Racks and cables

- A cable that goes straight from one port to the other no longer says that it **runs through** a cable manager, and
  the manager does not count it. The same goes for one at the rear, where the manager is at the front.
- A cable between two units next to each other goes straight from port to port when one is right above the other, also
  when each unit has a cable manager of its own.
- The words at the top while you connect a cable or add gear no longer cover the ports behind them. They fade under the
  pointer, and what is there can be taken.
- **Click a suggestion beside a rack and the list stays**, so the next one is a click away. It turned to the details.
- **No name beside a rack goes missing when you scroll.** What was half out at the top took the place of the one below.
- Turning the racks in 3D from close by no longer ends right in front of a plain side or roof, with nothing but grey in
  view. The camera keeps farther off there. A side panel, roof or base that would take about half of the picture or more
  fades away as you turn or zoom, on the left as on the right. It stays while you see all of it.
- **The bin beside "Unplaced gear" asks first** when the device is on the diagram too, and says how many links go with
  it. The same words with **Undo** follow every deletion among the racks.
- After **Show everything** in 3D the zoom in the corner is right at once, and not only when the pointer moves.
- In a narrow window, what is offered next after a cable no longer covers the cable tool.
- **The hint at a rack or in the plan goes away when you scroll on.** The name of a room lies over its racks when you
  are close, and no longer shows between them.

### Lists and spreadsheets

- **In a parts list with headings above the rows**, their columns decide, in any order and with others between them. The headings are no
  longer listed as "Not recognised".
- "1U server, 12" and "1U server: 12" are twelve servers. A number like 24 is only left alone where it may say
  the ports, as in "switch, 48".
- What it does not understand in a line now stands below it as "Not used", so no number is left out silently.
- Cells copied in LibreOffice Calc can be pasted into every text field on Linux with X11. Before, nothing came. On the
  diagram, rows from a spreadsheet open **Import**, and no longer become a picture of themselves.
- **A table says at each row when a name or an address is in your design already**, or stands in it twice,
  before you import it. A device whose name is there already is only added if you tick it.
- **"pi: server, rack 2 / U14" in a typed list is a server and its place.** It got the picture of a rack server.

### Finding your way

- **No note lies on the buttons of a window any more.** "Saved" stayed after an export and covered half of **Install and
  reopen**, so the press went to the note and nothing was installed. While a window is open, notes keep under it, and
  the window leaves room for them. "Saved" goes when another window opens.
- In a low window, **Protect with a password** and **Tidy by site** scroll instead of losing their buttons.
- **"lifelines" in the search finds the way there.** If that side is off, a line says where to turn it on.
- **The plan says names from afar.** Where the names are too small to draw, rest the pointer on something and it tells
  you what it is.
- **Names of zones, rings and rooms stay readable when you zoom out**, and are no longer cut or lost. Two power strips
  on one side of a rack no longer print their names over each other.
- **Names of rooms next to each other in the plan** no longer print over each other. Where the building and the room do
  not fit, the room is named.
- **The menu of the plan closes when a key does what stands in it.** After W, M, F2 or Delete it stayed open, even
  over the question before deleting.
- **A rule that matches no device says so**, in the panel, the documents and the exports. It said "Kept". **Why** tells
  what is missing, such as a server that goes by its role now and no longer by its type. A task about such a rule asks
  you, and is not ticked.
- **The Rules panel fits a narrow window.** Its right side was cut off, and the buttons of a rule squeezed its name into
  a narrow column. Now they go below it when there is no room beside it.
- **In Rooms, the names no longer cover the cupboard** when the cat or the cleaner is there.
- **Put everything back** in Rooms stays where it is while the words above it change.
- **The card of a tour goes away when you leave for another designer**, and is there again when you come back.
- **No key changes what is behind a window.** View keys such as Ctrl+Shift+R worked behind an open one.
- **The line of the feed test stays between the panels** in a window that is not wide, with **Restore** in sight.
- "Power over the cable" is no longer cut on the sheet.
- **"Done" goes away when you undo it**, and names keep their capitals.
- **Your projects say when nothing in them is saved yet**, instead of "Nothing drawn yet" and "0 devices" beside
  "Unsaved work".

### On your system

- **The Flatpak names the folder a file was saved in**, where the system tells it. It showed a path nobody knows.
- **The Windows installer says that your unsaved work is kept** before it closes NexMap, and the question before
  uninstalling says that projects and settings stay.
- **On Linux without working graphics, NexMap finds more ways to tell you**, and to bring you to the page that helps.
- On Linux, one line in the terminal says that there is no sound. It was eight for each sound.

## 0.7.1

Cables and plugs in the racks look like the real ones, from every side.

### Racks

- **Every cable ends in a plug of its own kind**, straight in its port: a latch for copper, two small plugs for
  fibre, a metal end for a DAC, a block for power. You see them in 3D, in **Row** and **Single**, from the front and
  the rear, and in the PDF or picture you export.
- **Cables in 3D are round and bend as cables do.** They lie beside each other where there is room,
  and go through the rings of the managers. A cable you add moves none that is there.
- **They stay the same while you turn the view.** Before, cables and plugs changed their form as soon as it moved.
- An empty jack shows on which side its latch goes.
- A cable you are drawing in 3D is as thick as it will be when it is plugged in.
- **The drawing you export says which cables go to other racks**, how many and where. They have a plug in their port.

### Fixed

- The dashes of a console cable and a telephone lead were missing in **Row** and **Single**, though the key showed them.
- Where cables cross each other or a port, the pointer takes what is in front. While you draw a cable, ports still
  come first.
- **Connect ports** never joins a port that your search no longer shows.
- The key of the cables shows fibre in the colours it is drawn in, OM4 apart from OS2.
- The details of a fibre with a module at one end say "OM4 fibre" and not "OM4 fibre, SFP+ to LC".
- **Paste a parts list** knows a leaf switch, and every item under its name in the library: "Patch panel (48)" is one
  panel with 48 ports, and no longer 48 panels.
- The words about a cable's run no longer come up under the pointer in the lower corner, where they took the press.
- **Connect ports** keeps its size after the first cable, so the button stays under the pointer.
- The tools say how near you are as soon as a design opens. It said 100% at first.
- The hint at a cable goes away when the view turns.
- A cable between two ports right above each other goes straight from one to the other. It ran to the cable
  manager and back on the same line, and looked cut off there.

## 0.7.0

Your whole network on one page, what runs on it, and what helps most.

### Lifelines: what runs on your machines

- **Lifelines** is the third side of a project: which services run on which machine, what each needs, and
  who uses it. It begins from the machines you have drawn or put in racks.
- **The Sheet** shows the whole design as one page that somebody understands who has never seen it. The
  networks are on top, everything hangs under the port it is plugged into, each machine lists what runs on
  it, and the foot says what stops. It draws itself, for three devices as for a data hall. Print it on A3,
  A4 or Letter, or save it as a picture.
- **What stops if…?** shows what goes with a machine, a service, a battery or the line to the internet,
  who notices, what would help, and in which order to bring things back.
- **Type in what there is**: a whole network as a list. What was understood stands beside it, and nothing is
  added before you say so. Try the example, or paste a list or a table from your notes. **Typed list** under
  **Export** gives it back in the same words. A Docker Compose file can be pasted too.
- **Plan** is for designing and documenting, by machine or by need. NexMap knows several hundred services
  with their usual ports and needs, and suggests them.
- **Rooms** shows the same design as a house. The cat finds the power strip, a digger meets the fibre, and
  you see who notices.
- **More to write down**, all of it optional: what is inside a machine, its storage, Wi-Fi names, what a
  network may reach, and from where a service is reached.
- **On a phone**: the interactive page has the sheet in one column, with search and what stops, in one file
  that needs no connection.
- A switch in the settings hides all of Lifelines. A project that has services still shows it.

### What helps most?

- One question, under **Health** and in the suggestions for the racks: which single thing would keep most
  going when something fails? "A second link from ACC-2 to CORE-2. Today ACC-2 and 3 others lose the internet
  if CORE-1 fails. With this, they keep it." NexMap has tried each line on a copy first.
- Point at a line to see it on the drawing. **Add it** does it in one step, and **Make a task** keeps it for
  later. What costs nothing is marked, and it says so when nothing would help.

### Your lists and drawings come in as they are

- **Excel workbooks** (`.xlsx`) can be imported as they are, and more names of columns are known, such as
  "Asset name", "Make/Model", "Building" and "Remarks". A long list comes in order, site by site.
- **A draw.io file** keeps its places. A frame round other shapes becomes a zone, and a title a note.
- **A list of cables** whose ports are not in the design yet becomes links, or makes the ports, in one press.
- **Open a file** takes any file that can be imported, and says what the others are.
- **A small shop** is a new way to begin: router, till, computers, printer, camera and Wi-Fi, without addresses.

### Passwords stay out

- **Lines that look like passwords** are left out of what you bring in, and named, so that you can keep them.
- What you type or paste yourself is never changed. A quiet line says so when it looks like a password.
- **Before you export**, it says where such lines are, and can leave them out.
- NexMap finds many, and not all, and earlier versions of a project keep what was in them. Look a page over
  before you share it.

### What next

- **Next up** in the library answers "what now?": at most five lines over all your projects, each with what to
  do, the reason, and one button. **Not now** puts a line away until tomorrow.
- A project's details have **Next** for that project alone. **Overdue** counts tasks and milestones too.

### Motion

- **You see where things come from and go**: what you add settles, what you delete fades, and Undo brings it
  back in its place. What you do counts at once, also in the middle of it.
- **Choose how much moves** under **Settings**, **Sound and motion**: **Follow my system**, **Full**, **Subtle**,
  which only fades, or **Off**. **Allow** is now called **Full**, and **Reduce** is called **Subtle**.

### Smaller things

- Type part of a name to find the type of a device, or anything else in a long list.
- **Tidy up** says when **Arrange in rows** would help more.
- The interactive page prints well: the drawing on one page, in colour and without its buttons.
- The search for devices knows more words, such as fibre modem, coordinator, hypervisor and dock.
- Moving about with hundreds of devices selected is twice as fast.

### Fixed

- **A console, a screen cable or a USB cable is no way for the network.** What stops was worked out as if it were.
- A device with a link of the type PoE stops with the switch that feeds it.
- A load balancer behind a router or a firewall no longer counts as a way out of the network. **The health score of some designs changes with that.**
- **Colour by VLAN** uses the colours that the VLANs have in their list.
- **Add a subnet** offers one for the first VLAN that has none, numbered like the others.
- Japanese, Chinese and Korean in a PDF or a picture have the letters that your system shows them in.
- "DHCP" as an address is no fault any more.
- The list of materials has no column for prices when nothing has one.
- Escape always closes the import window and the overview of sites.
- The name of a rack, a room or an organisation is never cut: a longer one from a file stays whole.
- A paste that is too long for a note is refused, and no longer cut without a word.

## 0.6.1

What you type in the racks is kept, also when you save or close in the middle of it.

### Fixed

- **Text in the details of a rack or its gear could be lost.** A name, a serial number or a note was only stored
  when you pressed Enter or clicked somewhere else. If you typed and then saved with the keyboard,
  closed the window or opened another design, the last field was left out, without a word. Now it
  goes with the rest, and names and notes are also stored whenever you stop typing for a moment.
- The same went for a name typed on the diagram itself, for the name of a rack or a room typed where it stands,
  and for a task being renamed in the library.
- **A note of more than 500 letters lost its end** when it was changed in the details of a rack, a room or gear, also
  when it had been written on the diagram. It stays whole now.

## 0.6.0

Tasks that finish themselves, and your logo on what you hand over.

### Tasks

- **Make a task** stands beside anything NexMap finds, in Checks, Health, Rules and the suggestions for
  the racks. When the design has put it right, the task is ticked by itself. It says what to do,
  such as "Give ACC-1 and ACC-2 different addresses". If the fault comes back, so does the
  task. What you tick or open yourself stays as you left it.
- **One task for all alike**, in the menu of a finding, counts down as you go: 4 of 6 left.
- Devices with open tasks have a small dot, which **Views** turns off, and the inspector lists
  their tasks. The library shows how far each task is.
- A task that you type about a device can be watched too, when it is certainly about something
  that NexMap has found.

### Your logo

- **Put a logo on a project**: a picture for light backgrounds, one for dark, or only one of them, and
  the name of the organisation. Choose a file, drop it or paste it. PNG, JPG, WebP and SVG.
  **Logo…** is in the **…** menu of both designers.
- It stands on PDFs, rack drawings, install packets, pictures, blueprints, interactive pages and
  documentation, always in a place of its own, and in NexMap beside the project's name.
- **Logo** in the export window leaves it out. Labels have it only when you ask for it. A safe
  copy never does.
- **Use for new projects** keeps a logo on this computer until you choose **Stop using it**,
  and **Use the logo of another project** copies one.

### Export

- **Addresses** in the export window puts the address of each device under its name, as on the
  screen. Until now they were left out without a word. The first time the switch is as the screen
  is, and then as you left it.
- The preview of an install packet and of a rack drawing as PDF shows the page as it will be.

### Safer pictures

- **Pictures are read in a process of their own**, logos and floor plans alike. One that was made
  to do harm can only stop that process, which has limits for its time and memory. Of a logo only
  pixels go into the project: no notes, places or scripts.

### Fixed

- Ctrl+Z in the library works while the details of a project are open.
- **A good floor plan stayed empty** when reading it was cut off, as with no memory left. NexMap reads it
  once more, and again when you come back to the design. An export left it out until the next start.
- The **Flatpak** said that a dropped file was gone when it may not read its folder. It now says so, with
  a button for the way that works.
- **Opening a copy of a project you have** showed the library and no design. NexMap asks which of the two you
  mean, and says if yours has unsaved work. A copy that becomes a project of its own opens at once, and gets
  the name of its file.
- `nexmap` with the name of a file that is not there opened the library without a word. It says so now.
- Warnings that were no longer true stayed, such as "open in another NexMap window" over the next project.
  They go when you try again, open something else or go to the library.
- Opening the file of the project on screen said that it was open in another window.
- A wide logo was left off small labels, "as there is no room", when half of the label was empty. It now
  stands where the label is free, and the words stay as large as they were.
- On Windows, a screenshot can be pasted, as a logo and on the drawing. It was refused as "a BMP file".
- On Windows, the pointer was busy for some seconds after a picture was opened or a logo chosen.

## 0.5.1

A rack that says "No risks" now means it, and files from strangers can do less harm.

### Fixed

- **A rack said "Health 100" and "No risks" while all its gear hung on one power feed**, when nobody had
  typed what the gear draws. The score, its words and the suggestions now go by the same test as
  **If a feed fails**, so the score of such racks goes down. NexMap also says when it cannot know,
  such as with a power strip without a rating.
- **A project or a picture made to do harm** could close NexMap, keep it busy without end or use up the
  memory. Such a picture is now left out, with a word in its place, and stays in the file. Nothing could
  be read or changed that way. Moving pictures show their first frame.
- **Lists saved as CSV** could still begin a formula inside a cell, in spreadsheets that split at semicolons.
- **With "Once a day", GitHub was asked at every start**, and the window with what is new never came.
- **A red word about work that could not be kept** stayed when the disk had room again, even over the next
  project. It now goes when the work is safe, which NexMap tries again by itself. Leaving a design whose
  work is not safe asks first.

### Fixed in the diagram

- **Large diagrams are drawn many times faster.** With 2,000 devices, moving about was not smooth.
- Devices that were pasted or imported landed far off the drawing when the project had gear that is only in
  a rack. They go under what is drawn.
- **Tidy up** said "It is tidy already" while a link ran behind a device. It now takes such links round, as
  **Arrange in rows** does too, and says so if one cannot get round. Both then show the whole drawing.
- Thousands of devices came in as a ribbon, and **Arrange in rows** put them in one endless row. Both make a
  block about as wide as high.

### Fixed in the racks

- From behind, a cable that goes to the front was drawn on the wrong side, on the screen and on paper. In 3D
  it was right already.
- In half of a screen with a scale of 150%, there was no **Export**, no **Save** and no **…**. They stay, and
  what there is no room for is in **…**.
- A device in a file can be at most 100 units high, and gear on the rails as high as its rack.

### Fixed in exports

- Names in several scripts came out as boxes in pictures and PDFs, when a design had an emoji or another
  letter that few fonts have. Arabic and Hebrew stand in the right order, and emoji are in the PDF as well.
- The list of what to export said "Rack Rack 1", and **Make and save…** sometimes waited for a second press.

### Fixed everywhere else

- What NexMap has finished with goes back to the system. After work on a large design that came to hundreds
  of megabytes.
- Comparing designs with very many places inside each other took minutes.
- In **All projects**, the last column of cards was cut off at the right on Linux.
- A double click on a project's card opened the project and **Add a device** as well.
- The word about a file that is a copy of another stayed, and covered what was opened after it.
- The keys in the **…** menu were hidden behind its scrollbar.
- "There is nothing to add" had a green tick, and a full disk was called "disk I/O error" at the start.
- The tours count, wait and explain better: the one of the racks no longer covers the list one takes gear from.
- On a small screen with a large scale, **Open my design** was below the edge of the first questions.
- On KDE, a window put beside another from full size had a gap under it.

## 0.5.0

Ports and parts as they are in life, and cables that say what they are.

### Ports and parts

- **Compose a device**: **Ports and parts** (the key E in the racks, a button on the diagram)
  draws the front and the back of any device. Add power supplies, network cards, storage
  adapters, management, console, USB and stacking ports, uplink modules, line cards and fans.
  Drag them, duplicate them, name their ports by a pattern, or take one out and leave a blank.
- **Ready-made layouts** for servers, switches, firewalls and more, and for some known models. Save
  your own as a template, and give it to many devices at once. A port with a cable is never
  taken away.
- **Gear from the library and the ready-made racks** come with a real back: supplies on both
  feeds, cards and the management port. Designs you have stay as they are.
- **Power follows the supplies.** Up to eight, each with its watts and feed, a cord and an
  outlet, and N+1 or N+N to say how many are spare. A device stays up as long as enough of them
  do.

### Something in between

- **When two ports do not go together by themselves**, such as SFP+ and RJ45, NexMap asks once
  what goes in between and offers what works: a module, a converter, another kind of cable or
  another port. **Connect as it is** is there too. For many cables, or a whole import, there is
  one question.
- What you choose is real: it is in the port or beside the gear, and in the materials with its
  number. The checks find the same in designs you have, as notes, with a button that puts it
  right. Opening an older design changes nothing.

### Kinds of cable

- **Each kind looks like itself**: copper, fibre, DAC, AOC, breakout, stacking, power, console,
  coax, USB and telephone, on the screen, in 3D, and on paper without colour. The key of the
  cables (K) names those in view, and shows, dims or hides each.
- New cables get the colour of their kind. The colours are yours to change in the settings.
- The diagram can be coloured **by cable**.
- A cable that is longer than its kind usually reaches is a note.
- A port that gives passive PoE gets a warning when the port at the other end is not made for it.
- The racks stand beside the key of the cables, where there is room.
- The cable list has the kind and the modules, and can be cut down to one kind. The materials
  count modules, and cables by kind and length.

### Import and export

- **Ports** can be imported from a spreadsheet or from the interface list of NetBox, and
  exported, with their connectors and modules. Output of a switch fills them in too.
- **Rack cables** can be imported from a spreadsheet, with the device and port at both ends,
  kind, length, label and colour. The list of cables that NexMap exports can be read again.
- **Ports from NetBox** come in from its JSON too, also console, power, front and rear ports.
- Imported links use the ports they name.

### A warmer welcome

- **The opening plays by itself**, in four seconds and without a sound, and asks two things in
  place of four. Enter, Enter, Enter gets you to work.
- **A short tour** in your first design, and one in the racks: a few cards that point at the real
  thing, with something to try. It never blocks, Escape ends it, and **Take the tour** in the help
  shows it again.
- **Show me**, in the window with what is new, goes through ports and parts, what goes in between
  two ports and the key of the cables, on a sample that is thrown away afterwards.

### On Windows

- **NexMap is in the Microsoft Store**, for Windows. It opens without a warning, and the Store
  brings new versions. It is the same app as the one with the installer.
- **One library for both.** Open the one from the Store once, and your projects, tasks, tags,
  versions, settings and unsaved work are there. Change back whenever you like, or keep both.
  Removing one leaves everything to the other.

### Updates

- **On Linux, the question for your password** says that NexMap wants to install its new version,
  in place of a line of code. This starts with the update after this one. What you
  allow can only install a newer NexMap that its authors have signed.
- **What's new, after an update**: the first time a new version opens, it shows what it brings and
  what it fixes. If you skipped versions, theirs are there too.

NexMap 0.3.0 to 0.4.0 open a design with parts and keep all of it, without showing the parts.

### Fixed

- A low soundness no longer stands in red beside "Nothing needs attention". It says in words what
  it means, and **Next** says what would help most. A small network without backups is as most are.
- A project that was saved before it had a name gives its file the first one, in place of
  "Untitled".
- A first design for the diagram and the racks is laid out so that no link runs through a device,
  and its cables have no arrows. The devices are those that are drawn.
- **Suggest** finds an address without a subnet, next to one such as 192.168.10.1/24. A notice that
  nothing was done has no green tick.
- "tablet" finds a tablet, and "phone" an IP phone before a phone system.
- Devices copied in one window can be pasted in another. A change of the settings, such as to dark,
  reaches the other windows when you go to them.
- On a lean Linux, a double click on a `.nexmap` file did not find NexMap. The packages now bring
  what that takes.
- **Links straight up or across could be missing** from the diagram when it was zoomed out, on an
  ordinary screen. They were counted, and nothing showed them.
- Messages such as "Saved" no longer cover the tools at the bottom.
- On Linux, `.nexmap` files have an icon, and a window that no longer fills a scaled screen keeps
  its buttons on it.
- On Wayland with a scale such as 125%, the first window was half as large as it should be, with
  **Continue** and **Save** out of sight. On a small screen it now fills it.
- The ready-made racks have a second power feed and better cabling where they lacked it. A new
  design no longer begins with poor health.
- On Linux without a service for file windows, NexMap says what to install.
- The Flatpak no longer names a made-up folder after an export.
- The first questions kept a computer without a graphics card busy, and so did every blinking text
  cursor.
- In the opening, Enter on **Back** went forward, and the answers could not be chosen from the
  keyboard.
- With large text in a small window, and after a change of the screen's scale, **Export** and **Save**
  were outside the bar of the racks.
- **A cable can go to gear that you drew.** Such gear has no ports yet, and the cable tool did nothing
  there. It now gets the usual ports of its kind in the same step, also in **Patch from the diagram**.
  Where no cable can go, NexMap says why.
- The name of a project is no longer cut in the racks where there is room for it.
- **A cable from the front of one device to the back of another** was missing from the rack
  drawing. On the screen it seemed to end in gear it does not go to. It is on both sides now, with a
  ring where it goes through.
- **A missing asset tag or model no longer lowers the health of a rack.** It is mentioned beside the
  score, so the score of many racks goes up.
- Two power supplies on one feed count as a risk, also when nobody has typed what they draw.
- The number beside **Suggestions** opens them. Links without a cable have a button that patches
  them.
- A design with devices and no rack is offered the empty racks first, and says what waits for one.
- The preview of a rack drawing shows the page that is saved. A wall rack drawn alone is larger, with
  less wall under it.
- Keys such as F work right after gear was dragged into a rack. They waited for a click.
- A device moved in 3D is named, with where it went and **Undo**.
- The small pictures of racks can be made out in the dark.
- In a small window, the button for the gear library says **Gear**.
- Two ready-made rooms had copper ports cabled straight to SFP+ ports. They now have the right
  uplinks.
- A stack is one switch, so its cables are no longer called a loop. Nor are console and USB
  cables.
- On Windows, saving waits when another program has the file open for a moment, such as a virus
  scanner or one that copies files to a cloud. It said that you do not have permission.
- On Windows with large text and a small screen, a new window fits above the taskbar. Its lower edge was behind it.
- **NexMap never closes without a word.** If the graphics of the computer cannot be started, a
  window of the system says so and opens the page that helps.
- **Looking for new versions works on a new Windows.** It said that a secure connection could not
  be made, until another program had been to GitHub.
- **Installed apps** in Windows lists **NexMap**, and no longer has the version in its name.
- The installer says so when Windows is too old. NexMap needs Windows 10 version 1803, from
  2018, or newer.

## 0.4.0

Large networks by site, handoffs people can read, and a first example to learn from.

### By site

- **Overview of sites** (the key O) shows each site as a card, with the number of its devices, the
  worst thing found there and its links to the others. Buildings, floors and rooms work too. It has a
  list to search. Opening a site shows its own drawing by itself, as it was. Nothing in the design
  changes.
- **Tidy by site** keeps each site together, with the links between sites in the room between them,
  and a zone round each if you like. A site that stands by itself already keeps its arrangement, and
  what is locked stays. One undo takes all of it back, and in a large design it can be called off.

### PDFs to hand over

- **An overview and a page for each** site, building, floor, room or saved view. Every device is on
  exactly one of these pages. Links that lead to another page have a number, and a list says where
  each goes on.
- **The preview shows every page** and says how large names will be on paper. It warns when they are
  too small to read.
- When a design does not fit on one page, **Whatever reads best** now splits it by site if most
  devices have a place.

### Network, rack or both

- **Belongs** says whether a device is on the network, only in the rack, or both, for one device or
  many. Unless you say, NexMap works it out.
- Gear that is only in the rack needs no links and is no finding, so the note that counted it is gone.
  A UPS or power strip with an address now counts as part of the network.
- **Show or hide rack-only gear** on the diagram. Exports have all of it, whatever the view shows,
  unless you leave it out there.
- **Put on the diagram** in the rack designer puts any one device there. It stays the same device.

### Learn by doing

- **Find the mistake** is a small office with one real mistake. A card takes you through finding it
  and putting it right, with the mouse or the keyboard.

### Put right

- **A new device no longer lands on top of another.** Added with a click in the library, the key A or
  the command search, it goes to the nearest free place, and so do copies. A device you drag still
  goes exactly where you let go.
- Hardware from the library is one step to undo, not two.
- **Fit to window** shows all of a design, however large it is. It used to stop at 5%.
- Very large designs are drawn faster when you see all of them.

### Windows and Mac

Installing, using, updating and removing NexMap is now tested on real Windows and Mac
computers. This came out of it:

- **NexMap starts on a new Windows.** It needed a library from Microsoft that many computers
  have and a new one does not, and said "VCRUNTIME140.dll was not found". It brings its own now.
- **Removing NexMap on Windows** while it is open left the program behind, and Windows no
  longer listed it. It now asks you to close NexMap first. Removing it also clears downloads of
  new versions. Your projects and settings stay.
- **Saving a file** begins in the folder where your documents are, also when Windows keeps them
  in OneDrive.
- If the Windows installer could not finish, NexMap says so at once, says what the reason may
  be, and has a button for the download page.
- An older version never takes the place of a newer one that you installed yourself while
  NexMap was open.
- On a smaller screen than last time, the whole window shows. Its right edge, with the buttons,
  could be off the screen.
- A full disk is called that on a Mac too, and so is a connection that is lost during a
  download.
- **Cmd+W** and **Close Window** in the **File** menu close the window on a
  Mac, and ask about unsaved work as the red button does.
- The Mac disk image shows what to do: NexMap on the left, Applications on the right.
- A second window opens a little to the right and below the first, and not on top of it.
- **Enter Full Screen** is in the **View** menu of a Mac once, and not twice.

### Linux

- NexMap opens on a system without any fonts, with the ones it brings along. It used to stop
  at once.

Designs from before open and look as they did. 0.3.3 and earlier open what 0.4.0 saves, with nothing
lost.

## 0.3.3

Vertical wall brackets, and updates on Linux that cope with what can go wrong.

### Vertical wall brackets

- **A new kind of rack for the wall**: a **Vertical bracket** of 1U to 6U, which holds gear
  flat against the wall where no cabinet fits. It is under **Bracket** when a rack is on a
  wall, among the kinds of rack, and in **Add a rack** and **New rack design**.
- **Its ports face up, down, left or right**, as you say. The flat views show the fronts
  turned towards you, so that you can read and cable them, and under them the gear as it
  hangs, to scale. Drawings on paper show the same. In 3D it hangs as in life.
- **Suggestions** say when gear is longer than its bracket or reaches the floor, when its fans
  blow at the floor, and when its ports are too high or too low to see. They go by what you
  have measured, and guess nothing.
- A rack changes to a bracket and back with its gear. If something cannot hang in one, such as
  a strip on the side rails, NexMap names it and changes nothing.
- A new ready-made rack, **Behind the counter**, shows one in use.
- NexMap 0.3.2 and earlier open such a design with nothing lost. They show the bracket as a
  small floor cabinet and keep what it is.

### Updating on Linux

Updating the `.deb`, `.rpm` and Arch packages is now tested on Ubuntu, Debian, Fedora, openSUSE
and Arch. This came out of it:

- If another program is installing something, NexMap waits for it, and says so after a minute.
  It used to stop at once with words that did not help.
- If a newer version was put there outside the app in the meantime, NexMap opens that one. On
  Fedora and Arch it put the older one back.
- After a wrong password you can choose **Try again**. The question for the password begins
  with what it is for.
- A full disk is called that, also while the package is installed.
- NexMap looks at what is in place before it closes, and stays open if that is not the new
  version.

### Put right

- In 3D, the slots that light up for a rack on a wall are where the rack hangs, and no longer
  near the floor.
- A height that a rack cannot have is told apart from one that its gear does not allow.

## 0.3.2

Rooms that you can manage. Areas are called **rooms** now, everywhere.

### Rooms

- **A room can be deleted**, from its details, its menu or with the Delete key. If there is
  something in it, NexMap asks whether its racks stay without a room, move to another one or
  go too, and names what else is there. One undo brings all of it back.
- **Racks go into the room you mean.** Every room has a plus, and **Add a rack** asks which
  room, starting with the one you are looking at. It used to put every new rack outside the
  rooms, even out of sight. It also adds several at once, with names in sequence.
- **An empty room stays** until you delete it, also after the project is closed, and says how
  to fill it. Drop gear on it, and it offers a rack. A rack design can begin with a room.
- **All rooms** (R) lists them with what they hold, to rename, sort, merge, copy and delete,
  and to find one of many. Rooms that only the diagram uses are listed there and stay out of
  the racks.
- **Choose several racks** by their names with Shift or Ctrl, or in a box, then move, copy or
  delete them together, or make a room of them. **Move to room** (M) works without a mouse.
- Rename a room or a rack where it stands: double-click its name or press F2. A button in
  the room's head looks at it alone, which a double-click did before.
- Duplicate a room with everything in it, merge two, and put one in a building or on a floor
  without going to the diagram.
- Racks in **rows** of a room stand together, with the name of the row under them.
- The right mouse button, or Shift+F10, opens a menu for rooms, racks and gear.

### Put right

- The buttons and the triangle of a room now follow its name when you scroll sideways.
- A rack pasted while another room is in view lands there, and not in the room it came from.
- Gear that was said to be in the room of its rack moves along with the rack.
- The message about a change goes when you undo that change. Its **Undo** button undid the
  step before it then.
- Tall windows such as **Add a rack** no longer reach under the title bar.
- An empty rack uses 0 kW and weighs 0 kg, and no longer minus zero.
- After you add a rack, the keyboard works on the racks at once, undo too.
- Gear in a ready-made rack that is added twice gets names of its own.
- The spreadsheets of racks say `room`, `from_room`, `to_room` and `cables_to_other_rooms`, and
  the list of rooms in the handoff package is `rooms.csv`.

### Examples

- **Server room with three racks** and **Two computer rooms**. The empty room and the data
  centre row stand in a room.

## 0.3.1

Two designers side by side, racks on walls and in several rooms, things that did not work as
they should, and cable lengths in metres.

### Network diagrams and rack designs

- **New project asks what you want to make**: a network diagram, a rack design, or both
  together. Then it offers what fits: ready-made networks, or empty floor cabinets, wall
  cabinets and open frames, an empty room, and ready-made racks. The first start asks too,
  and **New network diagram** and **New rack design** are commands of their own.
- Five rack designs to start from, with their cables in place: home lab, small office wall
  rack, edge site, server room rack and a data centre row.
- **A rack design stands on its own.** It has its name and **Save** at the top, opens on its
  racks, and says nothing of a diagram until you choose **Add a network diagram** or draw
  something. A network diagram says nothing of racks until you choose **Add racks**.
- The middle of the bar at the very top says which designer you are in, and leads to the
  other. A project opens on the side you used last.
- The library shows racks on the cover of a rack design, and how much is in it. **Kind**
  shows network diagrams, rack designs or those with both.
- Export opens on the rack drawing for a design that is only racks. Its documentation and
  handoff package leave out the empty diagram, and comparing shows the racks then and now.
- A server joined to two switches is no longer called a loop.

### Racks on a wall, and in several rooms

- **Racks hang on the wall.** Under **Where it is**, choose **On the floor** or **On a wall**,
  whether a wall cabinet is fixed, swings out or is open, and how high it hangs. It is drawn
  on its wall at that height, to scale beside floor racks, also in 3D and on every drawing.
  Wall cabinets in older designs do so at once.
- New kinds: wall cabinets of 4, 9, 15 and 18 units, an open wall frame and an open 4-post
  frame. The suggestions mention a rack that is too heavy for its wall or whose limit nobody
  knows, gear deeper than the cabinet, and gear nobody can reach behind it.
- **Areas** show which room each rack is in. Make one with a name and, if you like, a colour,
  and drag racks into it. Close an area, look at one alone, move a whole one, or see an
  overview of all. Areas are the rooms in **Places**, so labels, lists and **Colour by
  location** agree, and racks that have a place stand in its area at once.
- **Cables between areas** leave one and enter the other, and say where they go. NexMap does
  not guess their length: it asks, and says "not known" until then. The lists have **Areas**
  and **Between areas**.
- Rack drawings, install packets and documentation go area by area, with a list of contents,
  what each area holds, its note and its cables to others. Lists and labels can be limited to
  one area.
- Five sites to start from: a small company, an office on two floors, a shop, a warehouse and
  a school.
- Places can have a colour. A design that uses that, or a height above the floor, opens in
  0.3.0 but not in 0.1.0 or 0.2.0. Every other design still opens there.

### Everything else

- **Help opens the user guide**, a page for everything NexMap does.
- **Only ports that fit can be joined.** A power inlet or outlet does not take a network
  cable, an RJ45 jack does not take fibre, and a C13 outlet does not take a C20 inlet.
  Ports that do not fit the cable in your hand are faded, and NexMap says what would work.
  If it cannot tell what a port is, it lets you. Cables and links like that in older files
  stay as they are, and the checks and the rack suggestions help to put them right.
- **Cable lengths are in metres or feet**, wherever they are shown, typed, listed and
  exported. NexMap goes by your computer's region, and a setting changes it. Files hold the
  same lengths as before. The column in the exported cable list is called `length_m` or
  `length_ft`.
- **Open issues** in the library now counts what the checks find in each project. It counts
  in the background, and says when it cannot know, as with protected projects.
- **Tasks about a device.** Right-click a device and choose **Add a task**. The task shows the
  device's name and leads back to it.
- **Single points of failure** mean the same everywhere: devices whose loss cuts others off
  from the way out. The soundness score now goes by how much each one cuts off, so your
  only firewall counts for more than a switch with two desks. Scores will change. A router
  between your firewall and your provider now counts, and your provider does not.
- **Names of zones can be read in every export.** They had a thick outline in the zone's
  full colour. Zones with a faint colour from other programs stay faint, on screen too.
- A picture that is not locked can be dragged. A locked one shows a padlock, and you can
  draw over it.
- **Set gateway** no longer takes your own firewall for the gateway of a line to your
  provider. It takes the far end, or leaves it to you.
- Imports understand every name the app shows for types and looks, and the headings
  **Range**, **From device** and **To device**. Status, serial number, asset tag, owner and
  warranty are read back from an exported device list.

## 0.3.0

Many more things to draw, new versions from inside the app, and a promise about your
files.

### More to draw

- **Looks.** A type of device now comes in the forms it has in life: a camera is a
  bullet, a dome, a turret or a fisheye, and a switch is a small box, a rack unit,
  a stack or a chassis. Open a type in the library to see them, search for one by
  name, or change it later in the inspector, for one device or many. Nothing else
  about the device changes.
- 56 new types of device, for carriers, security, shops and meeting rooms,
  factories and buildings, homes, and software.
- The gear library for racks holds 120 kinds instead of 37, among them chassis with
  cards, angled and coax panels, fibre cassettes, level power strips, batteries,
  DC power, ducts, drawers and screens.
- Looks are carried by NexText (`look=dome`), spreadsheets, comparison and every
  export. Older versions open these files, draw what they do not know plainly, and
  keep it.

### New versions

- NexMap can look for new versions, once a day or only when you ask. It asks you first.
  You see what is new, download it and install it without leaving the app, and your
  work is kept before anything happens. Every new version is signed and checked.
- If a new version cannot open its window, the AppImage and the Mac app go back to the
  one before by themselves. Other installs open a page with the version before.
- **What's new** and **Report a problem** are in the Help menu. You see and can change
  everything in a report before your browser opens.

### Your files

- Whatever an earlier version saved opens in this one and in every later one, with
  nothing lost. A file, project list or settings in an older form are kept as they were
  before they are first changed. So is a damaged file that NexMap repaired to open.
- Projects say which app made them. The web app and NexMap for the desktop have projects
  of their own, which do not work with each other, so a web project is now refused with
  a reason instead of opened. Nothing already in your library is affected. If a file you
  saved with 0.1.0 or 0.2.0 looks like a web project, NexMap asks, and "It is a desktop
  project" opens it.
- NexMap no longer replaces a web project when you save over it.
- A project list or settings from a newer version are left as they are, and you are told.

## 0.2.0

The features the web version had and this one did not, and many it never had.

### Fixed

- **Editing a note no longer takes its formatting out.** In 0.1.0, changing the
  words of a note removed its bold, lists and alignment.
- Seven rare ways to lose work, such as closing the window while a first save
  fails, are gone.
- A copy of a password-protected version is now a project of its own. Before, it
  could be taken for the original.
- Giving duplicate VLANs new numbers keeps the first, and never picks a number
  that is in use or reserved.
- Dates on drawings follow your time zone.

### Racks

- See your racks in 3D: turn round them, open them and follow the cables.
- Notes, a title block and a cable legend beside each rack, on screen and in
  what you export.
- Drag the end of a cable to another port. Connect many ports at once, clone a
  rack, and copy gear between racks.
- Compare the cables that are drawn with the links on the diagram, and settle the
  differences.
- Put rack gear that is missing from the diagram on it, in one step.

### Diagram

- Write notes and descriptions with headings, lists, bold and code.
- Keep places as a tree of sites, buildings, floors and rooms.
- Every port shows its details and everything along its cable.
- Have a broken rule put right, one or all together. You see each change first.
- Before a delete, NexMap tells you which rules it would break.
- Save your rules to a file and use them in another project.
- Route links round devices, join devices into one network, and connect them to
  the internet.

### Projects and files

- Look at an earlier version before you bring it back, name it, or save it as a
  file. A version is kept before every large change.
- Compare a design with a file from someone else.
- Import pictures, such as a floor plan, and several files together.
- Choose exactly what an install packet holds, as PDF or as pictures.
- Take your settings to another computer.

### Safer with files from others

- Pictures lose the note of where a photograph was taken, also inside SVG files.
- Pictures made to use up memory or time are refused, or left out of a design
  that holds them.

## 0.1.0

The first version of NexMap for the desktop, for Linux, macOS and Windows. It
opens files from the web version.

### What is in it

- A network editor with 35 kinds of device, notes, zones, layers, saved views, a
  flat, isometric or blueprint look, and colouring by VLAN, subnet, site and more.
- Checks while you draw, rules in plain words, a health score, path checks and
  stress tests.
- A rack designer with 37 kinds of gear, cabling, power feeds and suggestions.
- A project library with folders, tags, tasks, milestones, versions and search
  inside every design. Unsaved work is kept if the app or computer stops.
- Export to pictures, PDF, documentation, spreadsheets, cable labels and starter
  device configurations. Import from spreadsheets, Visio, draw.io, GraphML, Nmap,
  NetBox and command output.
- Password-protected projects, and safe copies with private details taken out.

### Good to know

- The macOS and Windows versions are not signed, so the system warns you the first
  time you open them.
- The macOS version is for Apple silicon only.
- Pictures cannot be imported from a file yet. Paste them onto the drawing.
- Editing a note takes its formatting out. Version 0.2.0 fixes this.
