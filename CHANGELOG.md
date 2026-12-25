# Changelog

Notable changes, newest first. Versions follow [Semantic Versioning](https://semver.org).

## Unreleased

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
