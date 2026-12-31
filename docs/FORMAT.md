# Files, and the promise to go on opening them

**Whatever a released version of NexMap wrote opens in every later version, with nothing
lost.** This page says what is in the files, what may change and how, and what to do at
each release. Tests hold us to it.

## A project

A `.nexmap` file is one JSON object in UTF-8. It needs nothing outside itself: pictures
are stored in it, and nothing is ever fetched.

| Field | Holds |
| --- | --- |
| `schemaVersion` | The format, a whole number: 14, or 13, 12, 11, 10, 9 or 8 for a design with nothing in it that came later. |
| `minReader` | Optional. The oldest format whose readers may open and save this file. |
| `madeWith` | Which app made it: `"nexmap-desktop"`. |
| `appVersion` | The version that saved it last. |
| `project` | `id`, `name`, `createdAt`, `updatedAt`, `description`, `units`, and `logo`: which pictures are the project's logo |
| `layers`, `devices`, `links`, `objects` | The diagram. Ports are inside their device, as `interfaces`. |
| `vlans`, `subnets`, `locations`, `views` | What the diagram refers to, and ways to look at it |
| `racks`, `rackCables` | Racks and the cables in them. Which gear is where is on the device. |
| `portLayouts`, `joinChoices` | Ports and parts kept as templates, and what the design does without asking when two ports take something in between |
| `services`, `people`, `plugs` | What runs on the devices or is needed from outside, who uses it and looks after it, and what gear outside racks is plugged into |
| `floorPlans`, `roomOutlines`, `spots` | Plans of floors, where the rooms are on them, and where devices and racks stand |
| `invariants`, `customRules`, `enforcedRules` | The rules the design has to keep |
| `assets` | Pictures that belong to the design, each once: `id`, `kind` (`picture`), `width`, `height` and `href`, a `data:` address with a PNG or WebP, or a JPEG under a floor plan. A `drawing` in the place of `picture` is one kept as shapes, an SVG drawn anew from a PDF or an SVG, and only a floor plan shows one. Anything else in the list is kept as it is, and never shown. |
| `interfaces`, `customFields` | Reserved. Kept as they are. |

Every object has an `id` that is text and never changes. Things refer to each other by it,
never by name. The whole list of fields is in
[`crates/model/tests/shape/15.txt`](../crates/model/tests/shape/15.txt), and their meaning in
[`types.rs`](../crates/model/src/types.rs).

A project with a password is an envelope around that object, encrypted:

```json
{
  "format": "nexmap-protected",
  "version": 1,
  "madeWith": "nexmap-desktop",
  "kdf": { "name": "PBKDF2-SHA-256", "iterations": 600000, "salt": "…" },
  "cipher": { "name": "AES-256-GCM", "iv": "…" },
  "copy": "…",
  "data": "…"
}
```

`format` comes first. `copy` is only in copies, and tells them from the original.

## What came with each format

| Format | What it added |
| --- | --- |
| 9 | `floorMm` on a rack: how far its lowest edge is above the floor, in millimetres, when it hangs on a wall. `color` on a place. Both may be absent, and format 8 opens a file with them and keeps them. |
| 10 | On a device `parts`, each with an `id`, a `kind`, a place on one side in millimetres, and for a supply its `watts`, `feed` and `hotSwap`; and `redundancy`. On a port `partId`, which part it belongs to, and `module`, what is plugged into it. On a cable `kind` and `asIs`, and on a link `asIs`: somebody chose to join two ports without what belongs in between. On the design `portLayouts` and `joinChoices`. All may be absent. |
| 11 | On the project `logo`: `light` and `dark`, each the id of a picture in `assets`, and `organisation`. All may be absent. |
| 12 | `services`, `people` and `plugs`, and `batteryWh` on a UPS. All may be absent. |
| 13 | On a device `hostname`, `system`, `hardware`, `pools` and `wifi`. On a port `taggedVlans`. On a link `poe`, `speedDown` and `speedUp`. On a VLAN and a subnet `mayReach`. On a service `publicName`, `reach`, `throughId`, `poolId` and `size`. A subnet whose `cidr` is empty. All may be absent. |
| 14 | `floorPlans`, `roomOutlines` and `spots`. On a cable `estimatedFt` and `givenFt`: the length that NexMap estimated, or the one that somebody gave. Either counts only while `lengthFt` says the same, as an older version may change that and keep these. With neither, nobody knows which it is. On a service `project` and `container`: what a Compose file called them. All may be absent, and a file with nothing else of format 14 is written in an older one, which opens with these fields and keeps them. |
| 15 | On a service `startOrder`, `priority` and `runsOnNamed`. On a need `named`. On a cable `notes` and `status`. `purchases`: what somebody said of the list of what to buy. On the project `labelScheme`. All may be absent. |

The id of a picture is `sha256-` and the hash of its bytes in hexadecimal. A picture whose hash is another is not shown. Whatever
shows a picture refers to its id, and is named in `pictures_shown` in [`pictures.rs`](../crates/model/src/pictures.rs):
a picture that nothing shows is left out when the file is written, except from a file of a later format.

Of format 12:

- A **service** says where it runs in `runsOn`, a list: the first that is there is where it is, and
  the others are where it can move to. It may run on a device, on another service, as in a virtual
  machine, or on the internet. A **need** of a service or a person has `anyOf`, of which `atLeast` have
  to be there, one if that is absent. `role` says what a need is for, also while nothing fills it.
- Whatever refers to something does it with a `kind` and an `id`. A kind that a version does not know is
  kept and passed over, and so is an id that is not in the design, or a service that runs on itself. Nothing of
  that is taken out when a file opens: 0.3.0 to 0.5.0 leave such ends when a device is deleted there.
- `kind` of a service and `role` of a need are slugs of the [catalogue](SERVICES.md). They never change.
- `pictureId` is the id of a picture in `assets`, as in the logo. It is there once for all the services that use it.
- `suggested` marks what NexMap filled in and nobody has confirmed: on a need or a port `true`, and on a service
  the names of its fields.

Of format 13:

- `hardware` is what is inside a machine and has no place on its front or back. What has one is in `parts`.
  `kind` is one of a few words, and one that a version does not know is kept. `count` absent means one, and `size` is of each.
- A share is a **service** on its machine, of the kind it is served with, so that what uses it needs it and stops
  without it. `poolId` says which of the machine's `pools` it is on.
- `address` of a service stays what it was: whatever people wrote. Where it is a number, `publicName` has the
  name. `reach` is `open` or `inside`, and `throughId` the service that lets others in. Absent means that nobody
  has said, and nothing writes what was worked out.
- `mayReach` empty means that a network reaches nothing. Absent means that nobody has said. Who is let **in** is
  never stored, as it follows from the others. `only` narrows one line to something in it, in words.
- `poe` says whether a link feeds what is at its end. Absent, its `linkType` tells, as in every version before.
- A subnet without a range has a name, as a VPN may have. Versions up to 0.6.0 keep it, and say in the checks that
  its range is not valid.

Of format 14:

- A **floor plan** has units of its own, with `x` to the right and `y` down from the corner of a sheet of `width` by
  `height`. Everything on it is in these units. `metresPerUnit` says how large one is. Absent means that nobody has said,
  and then no lengths are shown. So setting the scale changes one number and moves nothing.
- `picture` says which entry of `assets` lies under it and how: a point of it is made larger by `scale`, turned by `turn`
  about its top left corner, and moved to `x`, `y`. So another picture takes its place while everything stays. What lies beside the
  sheet is not shown, so a part of a page is a smaller sheet, and all of the page is still in the file. `strength`, from 0
  to 1, says how strongly it shows. Absent, it is up to the program. `unsure` is true while a picture of another shape
  has taken the place of the one before, and nobody has said yet that it lies right.
- `locationId` of a plan is the floor, and of an **outline** the room. A room may have several outlines. Absent, or not
  in the design, it means that nobody has said which. A room and its outline go on without each other.
- A **spot** is where a thing stands: the middle of it. `what` has a `kind`, `device` or `rack`, and an `id`. A thing has one
  spot at most, and the first of several counts. It is not the place on the diagram, and says nothing about `locationId`
  of the thing: which room it stands in follows from the outlines. A spot of a device that is in a rack waits until the
  device is taken out again.
- `project` and `container` of a **service** are what its Compose file says as `name` and `container_name`, and what somebody
  wrote there since. Nothing is worked out for them, so absent means that nobody has said. Two services of one name with
  another project or container are two. A copy of a service has neither.
- All turns are in degrees clockwise. The turn of a spot says which way its front looks: 0 is down the
  sheet, 90 is to the left. Without it, nobody has said.

Of format 15:

- `named` of a need and `runsOnNamed` of a service are words from somebody's table that nobody has explained yet: what is
  needed, or what it runs on. They count only while there is no answer, so while `anyOf` or `runsOn` is empty. An older
  version may fill these and keep the name, which is then passed over. Whoever writes an answer takes the name out.
  What is open like this is not known. It never counts as something that is there, or as something that is missing.
- `startOrder` says when a service is started after a power cut: `first`, `soon` or `later`. It is a wish among things that do
  not wait for each other, and never puts one before what it needs. A word that a version does not know is kept.
- `priority` is the word of the table as it was written. Nothing reads it, so it may say something else than `startOrder`.
- `notes` of a cable is what somebody says about the cable itself, such as "Behind the ceiling". What hangs on it stands in
  the `notes` of the port.
- `status` of a cable is `planned` or `active`, where somebody has said it. Without it, a cable is still to come if a device
  at one of its ends is `planned`.
- `purchases` has one entry for each line of the list of what to buy of which somebody has said something. `kind`, `vendor`,
  `model`, `lengthFt` and `color` say which line: the list is worked out from the design each time, and a line that is
  not there any more is shown as one that has left it. `color` is a word, such as "Blue". `have` is what lies in stock and
  `spare` what to have over: pieces, or feet where `kind` is "Cable in the wall". `note` is anybody's. An entry with `own`
  is a line that somebody added for what no design knows, with its `name` and `quantity`.
- `labelScheme` of the project is the pattern that cables were last numbered by, such as `{panel}-{port}`. It is only there
  to be offered again: the labels themselves stand on the cables, and nothing changes them when it changes.

A design is written in the lowest format that holds it: 8 to 15. 0.1.0 and 0.2.0 refuse
every format above 8, and go on opening a design that has nothing newer. 0.3.0 to 0.5.0 open
a file of format 12 and keep all of it, but show nothing of its services. 0.3.0 to 0.6.0 do the same with a file of format 13, and 0.3.0 to 0.7.4 with one of format 14:
they say that a newer version saved it, show the diagram, the racks and the services as usual, and leave
out Whereabouts. They write the plans, their pictures, the outlines and the spots back as they were. When a device
is deleted there, its spot stays, and is passed over here. Their safe copy has no plans in it. 0.3.0 to 0.8.0
open a file of format 15 and keep all of it, and show an open need as one that nothing fills. 0.3.0 to 0.4.0 open
a file of format 10 and keep all of it, but show a device's ports without its parts, and
count a cord for each feed and not for each supply. 0.3.0 to 0.5.0 open a file of format 11 and keep
all of it, but do not show the logo. `format_of` in [`load.rs`](../crates/model/src/load.rs)
decides, and `PLAIN_VERSION` in [`factory.rs`](../crates/model/src/factory.rs) is that
older format. A file that has nothing newer is not upgraded, so no original is kept beside it.

Where a device belongs is a word in `topologyRole`: `logical`, `physical-only` or, since 0.4.0,
`both`. Absent means that it is worked out, and nothing writes what was worked out. Versions before
0.4.0 keep `both`, and work it out. The zone that **Tidy by site** draws round a site is an
ordinary zone whose `id` is `site-zone:` and the key of the site, so that it is found again.

How a rack is built is a word in `postType`: `two-post`, `four-post`, `open-frame`, `wall`,
`wall-swing`, `wall-open`, or, for a vertical bracket, `wall-bracket-up`, `wall-bracket-down`,
`wall-bracket-left` or `wall-bracket-right`, by the way its ports face. Its `depthMm` is how far
it reaches along the wall. New words need no new format. An older version shows one it
does not know as a cabinet on the floor, and keeps it.

## Which app made it

The NexMap web app has project files of the same shape, but the two kinds do not work with
each other. The mark in `madeWith` keeps them apart. Every save writes it, inside a
password and outside.

| `madeWith` | `appVersion` | What happens |
| --- | --- | --- |
| `nexmap-desktop` | any | Opens |
| `nexmap-web` | any | Refused, with no way round, unless the library knows the project |
| anything else | any | Refused, unless the library knows the project |
| absent | `0.1.0` or `0.2.0` | Opens. These versions wrote no mark. |
| absent | anything else | Most likely from the web app. The person is asked, and may say "It is a desktop project". |

Versions 0.1.0 and 0.2.0 opened web projects and kept the web app's number when they saved
one. So nobody is asked about a project that is **in the library already**, and it is
marked at its next save. Those versions also kept the web app's mark when they saved, and
may still do so on another computer that shares the folder, or have done in a backup. So a
project the library knows by its id is never refused, whatever its mark. When a damaged project list is made
again, unmarked files in the library folder are taken for the person's own.

A file that is refused is never changed, moved or replaced. The code is in
[`crates/model/src/origin.rs`](../crates/model/src/origin.rs) and
[`crates/library/src/origin.rs`](../crates/library/src/origin.rs).

## What may change, and how

Unknown things are kept, in every released version: fields on the design, its project and
every object with an `id`; kinds of device; kinds of object; and words in fields that hold
one of a few words.

So **a new word, such as a new kind of device, needs nothing**. Older versions show it as
something plain and write it back.

**`wall-outlet` is reserved** as a type of device: a network outlet in a wall. It is known to 0.8.0 as something
a run passes through, between two ports that name each other in `throughTo`; no version makes it yet. 0.8.0 follows a
cable through it, never says that it is missing from the diagram or from a rack, takes one with
nothing plugged in for no fault, never offers to remove a cable that leads to one, and counts it as a device of a type it
does not know. 0.3.0 to 0.7.4 keep it, and take it for the end of the run. The word must not be used
for anything else. [`outlets.nexmap`](../crates/rack/tests/outlets.nexmap) is a sample with some, and does not change.

**Any other change makes a new format**, even a new field that may be absent:

1. Raise `SCHEMA_VERSION` in [`factory.rs`](../crates/model/src/factory.rs).
2. Decide on `MIN_READER` beside it.
   - Leave it if version `MIN_READER` can open the new file and save it without losing
     anything or getting it wrong. A new optional field on an object with an `id` is like
     that. So is a new list at the top.
   - Raise it to the new format if not. Changing what a field means or holds is like that.
     So is anything new inside the small parts that have no `id`, because older versions
     do not keep what they do not know there: the blocks, spans, `anchor` and `leader` of a
     note, a link's `waypoints`, a cable's ends and a view's `camera`.
3. Add a step to `STEPS` in [`upgrade.rs`](../crates/model/src/upgrade.rs), with a test. It
   works on loose JSON and takes a file from one format to the next. It may do nothing. It
   does not compile without one. Never change a step that has been released.
4. Add the new field to `crates/model/tests/support/maximal.rs`. That does not compile
   without it either.
   If only some designs use the new field, let `format_of` in `load.rs` write the others as
   before.
5. Record the shape: `NEXMAP_RECORD=1 cargo test -p nexmap-model --test guard`. Add the
   line it prints to `FORMATS` in `crates/model/tests/guard.rs`. Never change the line or
   the file of a format that has been released.
6. Make sample files: `cargo run -p nexmap-app --example corpus -- write`.
7. If the upgrade changes anything in an old file, list it in `upgraded` in
   `crates/library/src/corpus.rs`, with the reason.

### Values out of range

A value that cannot be right is limited as the file opens, the person is told, and the original is
kept (see [Older files](#older-files)). `LoadError` and the rules in
[`load.rs`](../crates/model/src/load.rs) have the whole list. A rack is at most 1,000 units high
(`ruHeight`). So is what stands beside the units (`mount` is `rail`). Any other device, and a port
layout, is at most 100 (`ruSpan`, since 0.5.1; before, all could be 10,000). A place on the diagram is at most 10,000,000 from the middle.

Never remove a field, a word or a step because nothing writes it any more. Something once
did.

**The catalogue** is the list of projects, with folders, tags, tasks, versions and unsaved
work, in SQLite. It changes only by a new step at the end of `MIGRATIONS` in
[`schema.rs`](../crates/library/src/schema.rs). Words stored there never change.
Its `settings` table also has a row for each project without a password, called `design:` and
the project's id: which side the person was on last, whether there is anything on the diagram
and in the racks, how many rack units are used, and how many services there are. All but the side is worked out from the
file, and again whenever the file is not the one it was worked out from. So versions that do
not know these rows, 0.3.0 and before, lose nothing by them and need no new step. Another row, `logo`, holds the logo for new
projects under `usual`, with its pictures, and whether exports have the logo, `onExports`. Versions that do not know
it leave it alone. So does the row `export`, with `addresses`: whether exports show the address of each device.
What NexMap watches for a task is in the `notes` of the task, after a person's own: a line that
says so, and one with `nexmap-watch:` and JSON in base64. It is neither a column nor a table, because 0.5.0 uses the
same catalogue. That version refuses a newer form, cannot merge a table with more columns, and
seals and copies only what it knows. Notes it keeps whole. See
[`watch.rs`](../crates/library/src/watch.rs). A new kind of subject, or a new field, needs no new step.
Beside the shape, the row `design:` also has `warranty`, the days on which warranties end with a few names,
and `faults`, what the checks found and what to do about it. Each says which `file` it is of, as 0.5.0
notes a new file in the row and leaves these two behind. Then they do not count until the file is read again.
`looked` is the file that was looked at for both last, also when there was nothing to note.
The row `notNow` has what was put away under **Next up**: the `day`, and `lines` with an id and how the thing
was then. It has no names, and counts on that day only.
`taskDots` says whether devices with tasks have a dot.
On Windows two NexMaps may share one catalogue, from the Store and from the installer, and an
older one may have a list of its own that is merged in: see
[`shared.rs`](../crates/library/src/shared.rs). A new step in `MIGRATIONS` that adds a table or a
column has to be told to `merge` there. **Settings**
have a form of their own, with `FORM` and `STEPS` in
[`values.rs`](../crates/app/src/settings/values.rs), and `minReader` works for them too.
They also say which tours were shown. Settings that do not say so are from someone who knew
NexMap before it had any.
Tests guard both in the same way and say what to do. **The password envelope** has
`VERSION` in [`vault.rs`](../crates/library/src/vault.rs): a new one must go on reading
the old.

## Older files

They are upgraded in memory when they open. Nothing on disk changes until the first save.

- Before the first save in a newer format, and before the first save of a file that had to
  be repaired to open, the file is kept byte for byte beside the
  project, as `Office (format 7).nexmap-original` or
  `Office (before repair).nexmap-original`, and the person is told. If it cannot be
  kept, nothing is saved. If the project gets its first password in that same save, the
  kept file gets it too, and opens to the original.
- Before the catalogue is upgraded, a copy is kept beside it as
  `catalogue.before-upgrade-….sqlite`.

## Newer files

A file with a higher `schemaVersion` opens if its `minReader` is one this version reads.
Whatever is not known is kept, and so are `schemaVersion` and `minReader`, so that the
newer version does not upgrade the file twice. A later version that lets older ones in must
cope with what they may have edited.

Any other newer file is refused with the advice to update, and stays as it is. So is a
newer catalogue: the app then opens without a library and says so. Newer settings are used
as far as they can be read, and are not written over.

0.1.0 and 0.2.0 do not know `minReader` and refuse every format above 8.

## The sample files

[`crates/library/tests/corpus`](../crates/library/tests/corpus) has a folder for each
released version, written by that version itself: a design that uses everything, one with a
password, a catalogue, a settings file and a rules file. All of it is invented. The
password is `invented for the tests`. Those of 0.1.0 and 0.2.0 also have a web project, as
these versions saved it.

The tests open every file, compare it in full with what is saved again, and open that. They
do the same for the catalogue and the settings. Folders of released versions never change.
`next` holds what has been added since the last release.

## Before each release

1. Raise the version in `Cargo.toml` and name it in `CHANGELOG.md`.
2. `cargo run -p nexmap-app --example corpus -- write` makes this version's sample files
   and removes `next`.
3. `cargo test --workspace`. If a test here fails, mend the code and not the samples.
4. Look at the difference in git. No folder of an earlier version may be in it, and no
   line of an earlier version in `FORMATS`, `STEPS` or `MIGRATIONS`.
5. Commit the samples, then tag. The release workflow runs
   `cargo run -p nexmap-app --example corpus -- check` and opens every version's files
   again. It makes no draft if either fails.
