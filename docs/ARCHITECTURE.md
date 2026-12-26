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
| `nexmap-picture` | Pictures from anywhere, made safe to keep and to draw | nothing of ours |
| `nexmap-import` | Reading other formats and command output | model, engine, picture |
| `nexmap-export` | SVG, PDF, images, documents, CSV, device configs, labels | model, engine, plan, rack, art, picture |
| `nexmap-library` | Projects on disk: catalogue, search, tasks, versions, recovery, encryption | model |
| `nexmap-art` | Icons, device models and illustrations, all drawn as geometry | nothing of ours |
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
only what is signed with a key compiled into the app. NexMap from the Microsoft Store does not use it
at all. Nothing calls it before the
person has asked or agreed. Problem reports, the
guide and the download page open in the person's own browser; the app does not fetch or
send them.

**One library on Windows.** An app from the Microsoft Store gets an AppData that Windows
mixes with the real one and deletes with the app. Two catalogues in it wrote over each other when
we tried. So NexMap from the Store keeps nothing there: its folder is `.nexmap` in the person's
own, and a NexMap from the installer uses that too once it exists.
[`shared.rs`](../crates/library/src/shared.rs) brings an older list over and never changes it.
Do not write to AppData, the registry or the program's own folder without asking which kind of
install this is.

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
