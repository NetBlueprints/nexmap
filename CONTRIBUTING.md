# Contributing

Thank you for helping. Bug reports, ideas and code are all welcome.

## Before you start

For anything larger than a small fix, open an issue first so we can agree on
the approach. Read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): its rules are
what reviews check against.

## Set up

```sh
git config core.hooksPath .githooks
```

This turns on a check that stops private details, such as your home folder path
or a personal email address, from being committed. It also asks you to commit
with your GitHub no-reply address. You can list your own private words, one
regular expression per line, in `.git/privacy-denylist`, which is never shared.

## Before you open a pull request

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

- Add a test that fails without your change.
- If a test says that the shape of a saved project, the catalogue or the settings has
  changed, follow [docs/FORMAT.md](docs/FORMAT.md). Do not just change what it expects.
- If you changed how something looks, attach pictures in light and dark. This
  draws them without opening a window:
  `cargo run -p nexmap-app --features frames --example frames -- <folder>`
- **Whatever people can meet in the app is in the guide**, in [docs/guide](docs/guide). If
  you add or change something, change its page in the same pull request. Tests read the
  app's own lists of commands, settings, devices, findings, imports and exports, and say
  which page lacks what. They also try the examples and follow the links.
  - Write for someone who has never seen the app: task first, short sentences, the words
    that are on the screen.
  - `shortcuts.md`, `device-types.md`, `rack-gear.md` and `glossary.md` are made from the
    code. Do not edit them. Run `NEXMAP_RECORD=1 cargo test -p nexmap-app --lib guide`,
    then the same without `NEXMAP_RECORD=1`.
  - A new page goes in `nav.json`. Pictures are WebP, in light and dark, at most 1600
    pixels wide and about 150 KB.
- Use only invented names and documentation or private addresses in examples.

By contributing you agree that your work is released under the MIT licence.
