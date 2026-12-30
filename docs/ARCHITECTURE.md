# Architecture

NexMap is a local-first desktop app for drawing, checking and documenting
networks and server racks. No account, no cloud, no telemetry. The app opens a
network connection for one thing only, new versions of itself, and only once the
person has agreed.

## Crates

| Crate | Holds | May depend on |
| --- | --- | --- |
| `nexmap-model` | Document types, loading and upgrading files, undo history | nothing of ours |
| `nexmap-engine` | Facts about a design: addresses, validation, rules, health | model |
| `nexmap-plan` | Changes and what-ifs: path check, stress test, layout, addressing, NexText, templates, compare, redact | model, engine |
| `nexmap-rack` | Rack placement, power, cabling, gear catalogue, rack drawings | model, engine |
| `nexmap-advice` | What helps most: the few single changes that keep most going when something fails | model, engine, plan, rack |
| `nexmap-ground` | Floor plans: their scale, the outlines of rooms, where devices and racks stand, and finding them | model, engine, plan, rack |
| `nexmap-services` | The kinds of service that homes and offices run: names, ports and needs, and finding them. See [SERVICES.md](SERVICES.md) | model |
| `nexmap-images` | The pipeline for pictures that people bring: taken in, drawn anew, read back; plans from PDF files | picture |
| `nexmap-picture` | Floor plans and other pictures on the canvas, made safe to keep and to draw | nothing of ours |
| `nexmap-import` | Reading other formats and command output | model, engine, picture, services |
| `nexmap-export` | SVG, PDF, images, documents, the Sheet, CSV, device configs, labels | model, engine, plan, rack, art, images, picture, running, services |
| `nexmap-library` | Projects on disk: catalogue, search, tasks, versions, recovery, encryption | model |
| `nexmap-art` | Icons, device models and illustrations, all drawn as geometry | nothing of ours |
| `nexmap-running` | What runs on the machines: the plan of it, changing it, and what stops when something fails. A design as a place: rooms, gear and people | model, plan, rack, art, services |
| `nexmap-update` | Looking for, checking and installing new versions; reading release notes | nothing of ours |
| `nexmap-sound` | Interface sounds, all synthesised | nothing of ours |
| `nexmap-app` | The interface, built on gpui-kit | everything |

Only `nexmap-app` knows about the interface. Everything else is plain Rust that
runs, and is tested, without a window.

## Rules

**The document is a value.** `Document` clones in constant time because its
collections share storage. Undo keeps earlier documents. Analysis takes
`&Document` and returns plain data, so it can run on another thread from a clone.

**Never panic on input.** Files, pasted text and typed fields are untrusted.
Return `Result` with a `thiserror` enum whose message can be shown to a person.
No `unwrap`, `expect` or unchecked indexing on anything derived from input. Put
limits on size, depth and count, and say in the error which limit was hit.

**Keep what we do not understand.** Unknown fields and words survive load and save.

**Old files always open.** Whatever a released version wrote opens in every later one,
whole. Tests fail when the form of a file, the catalogue or the settings changes without
the steps in [FORMAT.md](FORMAT.md).

**Speed budget.** A design with 5,000 devices and 10,000 links should validate
in under 50 ms in a release build. Avoid anything quadratic in devices or links.

**One way out.** Only `nexmap-update` uses the network. It asks GitHub and nobody
else, over HTTPS, sends nothing that tells one person from another, and believes
only what is signed with a key compiled into the app. Nothing calls it before the
person has asked or agreed, and NexMap from the Microsoft Store never does. Problem
reports, the guide and the download page open in the person's own browser; the app does
not fetch or send them.

**One library on Windows.** An app from the Microsoft Store gets an AppData that Windows
mixes with the real one and deletes with the app. Two catalogues in it wrote over each other when
we tried. So NexMap from the Store keeps nothing there: its folder is `.nexmap` in the person's
own, and a NexMap from the installer uses that too once it exists.
[`shared.rs`](../crates/library/src/shared.rs) brings an older list over and never changes it.
Do not write to AppData, the registry or the program's own folder without asking which kind of
install this is.

**One pipeline for pictures.** The logo of a project, and any picture that a person gives to
something in a design, goes through `nexmap-images`, and nothing may go round it. No other
code decodes, stores or draws such a picture.

1. The bytes are counted before they are read. The first of them say what the file is, and
   not its name. PNG, JPEG, WebP and SVG are taken, and anything else is refused by name.
2. The size is read from the header: at most 50 million pixels and 16,384 on a side. An SVG
   is looked through for entities, depth, and what it comes to once everything it uses again
   is in place. A picture inside goes through the same checks, a drawing inside does not go
   on, and nothing outside the file is looked for.
3. Decoding happens in a process of its own: the app starts itself with `--read-picture`,
   first thing in `main`. It is ended after ten seconds, at 1.5 GB of memory, and when the
   dialog closes. Where no process can be started, a thread does it.
4. Only pixels go on: upright, in sRGB, without clear or white margins, at most 2,048 on a
   side and 512 KB, as PNG or WebP. A coloured ground belongs to the picture.
5. `nexmap-model` keeps a picture once, under the hash of its bytes, with a limit of 20 MB
   for a design. What nothing shows is left out of the file when it is written. The open
   design keeps it, as undo may need it, and shares it between steps.
6. Reading back trusts nothing: kind, size and hash are checked again, and it is unpacked by the
   process below. What fails stays in the file and is not drawn. Opening a design decodes none.
7. `crates/app/src/pictures.rs` keeps small copies for the screen, made aside, up to 64 MB,
   and gives them back on the graphics card too. A frame never waits for one. What is exported
   as pixels has them made to the size they come out at, by `to_measure` in the same crate.

A new thing with a picture refers to it by id, and adds itself to `pictures_shown` in
`crates/model/src/pictures.rs`. Floor plans on the canvas are older, are kept as drawings,
and have a crate of their own, `nexmap-picture`.

**A PDF is never kept.** `pdf` in `nexmap-images` reads one page of it and gives back a drawing
that goes on like any other picture on the canvas. `PdfFile::pages` lists the pages with their
size and a small picture, and `PdfFile::page` reads one. No window uses it yet.

1. It all happens in the process of `--read-picture`, and there alone. Where none can be started
   it says so: no thread does it, as the library has no limits of its own that would hold.
2. The limits are 100 MB, 1,000 pages to choose from, two million objects, ten seconds and
   1.5 GB, and paper from a centimetre to twenty metres. Each one that is met is said in words.
3. `shapes.rs` writes an SVG with whole hundredths of a millimetre: lines, areas, letters as
   outlines, hatches, runs of colour and small pictures. What an SVG cannot say in that way is not
   left out. The page is then kept as pixels, as is a scan and what has more than 600,000 corners,
   and the plan says why.
4. The page in millimetres is on the plan. A scale that is written on it is only a suggestion.
5. Nothing in the file is run, no link is kept, and nothing outside the file is looked for. For a
   typeface that is not inside, one that is built in takes its place.

**One place for motion.** [`motion.rs`](../crates/app/src/motion.rs) decides what moves, how
long it takes and when a frame is asked for. A test fails when any other file makes an
animation or asks for a frame.

1. There are three levels. Full is all of it. Subtle fades, and nothing changes its place: it is
   what the system's wish for less motion gives, and drawing without a graphics card. Off is
   nothing at all, not even a blinking cursor, and a wait says so in words.
2. A `Beat` names what moves, and has its time and the least level it plays at. A `Run` is a beat
   since a moment. Where it does not play it is over at once, so changing the setting ends what
   is under way.
3. The document has changed before anything moves, and only the picture follows. Pointing, saving,
   exporting and undoing never see anything on its way. Input counts at once. A new way begins
   where the thing is seen, not where the last one began.
4. On the diagram, `editor/moves.rs` compares the designs before and after an edit, and draws the
   picture on its way with a design of its own that nothing else sees. Above 300 things nothing
   travels. In the racks `rack/slides.rs` does the same with gear. `examples/moving.rs` times it on
   2,000 devices.
5. What has closed is gone at once. Only its ground and an empty card fade, painted by `clears` at
   the end of the window without anything that could take a press.
6. When nothing moves, no frame is asked for. A test counts them after every command.
7. The setting is kept as the word `less` and `motionOff` beside it, so that a version that knows no
   Off still moves less.

**Tasks follow the checks, and never ask for one.** `crates/app/src/watch` reads what the checks
have found for other reasons, once the answers are about the design as it is and it has been left
alone for two seconds, or saved. A finding is known again by its `Key` in `nexmap-engine`, never by its words.
"Not found" counts only where the check could have found it: see `Code::is_settled` and
`suggestions::is_settled`. A new check says there when it stops early or has nothing to go by. What a task tells the person to do is in `watch/words.rs`, which does not compile
while a code has no words, and `to_do` of a suggestion. What becomes of
a task is decided in one place, `Task::seen` in `nexmap-library`, on the row as it is at that moment, so what a person has
just said about it wins.

**What next opens nothing.** [`home/next.rs`](../crates/app/src/home/next.rs) works out **Next up** from the
`Snapshot` of the library, in the background and as part of reading it.

1. The order is `Step`, then a rank. It is in the guide, and changes there too. Nothing is random and
   nothing depends on the hour, so the same library on the same day gives the same lines.
2. What a design says about the days to come, its warranties and what the checks found wrong, is noted by
   [`ahead.rs`](../crates/library/src/ahead.rs) when the file is read for another reason: a save, a scan or the count of
   open issues. It carries the hash of its file. The row also has `looked`, the file it was noted for,
   so that a count by 0.5.0, which notes the number alone, is followed by a look of ours.
3. "Not now" is a row among the settings for one day, with ids and marks and no names. 0.5.0 leaves it alone.
4. Of a locked project only what the list shows without the password may be in a line.

**Pictures are read in another process.** Whatever looks further into a picture than its first
bytes is in `work` in `nexmap-picture`, and `work` runs in a process: the app starts itself with
`--read-pictures`, gives it bytes and gets pixels back. It stays for the next picture, for a
minute, and is replaced when it has gone. The checks for drawings made to never end run in there
too, and come first, but nothing hangs on them alone.

- *Time*: after 20 seconds it is ended, on every system. It also ends by itself when it is left.
- *Memory*: 2 GB (1.5 GB for logos). The allocator in [`limit.rs`](../crates/picture/src/limit.rs) counts
  what our own code asks for and ends the process there, on every system. Behind that the system
  holds what is not counted: `RLIMIT_DATA` on Linux, a job object on Windows. macOS keeps to no such
  limit, so there the count is alone. All decoders are in Rust and are counted.
- Where it cannot be started or does not answer, a thread does the work with the checks in front, and
  the same time limit. A picture is never left out for want of a process.

It runs as the same person with the same rights: it keeps a picture from taking the app down, and is
no sandbox. It needs no permission in Flatpak or the Microsoft Store, as a program may start itself.

**Advice promises only what the tests say.** `nexmap-advice` answers "What helps most?" for the
network and the racks. It has no view of its own about failures. One pass of the search behind
single points of failure, `losses` in `nexmap-engine`, puts hundreds of changes in order. The best are
then made on a copy, and `StressTest` and `FeedFailure` say what is lost before and after: the words
come from that, and a change is dropped if anything else gets worse or a kept rule breaks. A new
kind of change goes in `Change`, with how it is made in `apply` and how it is said in `words.rs`, and
the tests hold it against every ready-made design and 2,200 random ones. A line can be kept as a
`Promise`: who goes on when what fails. The watched tasks hold it against each later design (`Subject::HOLDS`), so
they go by the effect and never by the link or device that was proposed. It never proposes what the
tests cannot see, such as a UPS, or what nobody knows, such as a second supply that is not written down.

**One sheet for the screen and for paper.** `nexmap_export::onesheet` lays a design out as marks
that carry a meaning and no colour. The app paints them, and PDF, SVG and pictures are drawn from the
same ones, so what is on the paper is what was on the screen. Asking what stops changes how marks are
painted and never where they are, so nothing moves. The type is never smaller than 6 points: what
does not fit is counted or gets a page of its own. `Facts` says what is known, and what nobody has
written down is left out or said to be missing. `nexmap_running::sizes` has designs from three devices
to a data hall, and tests hold every one to it: no words over each other, no cable over a card,
everything on some page, no jump when one device is added.
The interactive page has the same facts in one column, written by `onesheet/phone.rs`. It cannot work
anything out, so what stops without each thing is in it as a list.

**What is live is documented.** Everything people meet in the app is in the user guide,
[docs/guide](guide). Tests in `crates/app/src/guide.rs` read the app's own lists and fail
when something is missing.

**Privacy.** Examples use documentation addresses (`192.0.2.0/24`,
`198.51.100.0/24`, `203.0.113.0/24`, `2001:db8::/32`), private ranges and
invented names. No real person, host, path or company network appears in code,
tests, docs or pictures.

## Style

- `cargo fmt` and `cargo clippy --all-targets -- -D warnings` are clean.
- Comments say why, not what. Public items have a one-line doc comment.
- Tests are named for the behaviour they protect.
- Words shown to people: short plain sentences, sentence case, British spelling,
  no exclamation marks, no blame. Say what happened and what to do.
