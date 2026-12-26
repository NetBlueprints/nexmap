# Releasing

1. Give `CHANGELOG.md` a section for the new version, headed `## 1.2.3`. The app shows
   it to people before and after they update, so write it for them. Headings, lists,
   bold, `code` and links to this repository are understood.
2. Change `version` in `Cargo.toml`, and run `cargo check` to update `Cargo.lock`. Put the
   same version in `docs/guide` (`nav.json`, `index.md`, `install.md`): a test checks it.
3. Bring the guide in [docs/guide](guide) up to date. Everything new in `CHANGELOG.md` has
   to be told there, and what is gone has to go. Give `version` in `nav.json` and the
   version in `index.md` and `install.md` the new number. Draw pictures again
   where a screen has changed. `cargo test -p nexmap-app --lib guide` says what is missing.
   The website shows this folder.
4. Run `cargo run -p nexmap-app --example corpus -- write`. It keeps sample files of this
   version, so that every later one is tested with them. See [FORMAT.md](FORMAT.md).
5. Push a tag such as `v1.2.3`. The release workflow builds everything and leaves a
   draft release. If you push the tag again, the draft gets the new files. A release that
   is published already is left alone.
6. Read the draft and publish it. From then on the app offers it to people.
7. Look at the run of **Updating packages** that this starts. It updates an older released
   package to the new one on Ubuntu, Debian, Fedora, openSUSE and Arch, once by the app's own
   window and once for each thing that can go wrong. It uses only what anyone can download
   and has no access to the key. Its pictures are kept with the run. Start it by hand to
   begin from another version. **Updating on Windows and Mac** starts with it, and does the same
   for the installer and the disk image. Its pictures are worth a look: they show the
   app as people on those systems see it.

## How the app finds a new version

Each release holds `update.json`, which lists its files with their sizes and
checksums, and `update.json.sig`, an ed25519 signature over its exact bytes. The app
reads both from the latest release and believes them only if a key in `PUBLIC_KEYS`
signed them. A pre-release is never the latest, so the app does not offer it.

If a change makes the file unreadable for older versions, raise `FORMAT` in
`crates/update/src/manifest.rs`. Older versions then send people to the download page.

## The question for the password on Linux

The deb, rpm and Arch packages bring along a helper, `/usr/libexec/nexmap/install-update`, and
a polkit policy with the words the system asks in. `crates/update/src/admin.rs` is the whole of
the helper. Any program of the person's can call it, so it believes nothing it is told:

- It takes no arguments, no environment and no paths. It reads one stream: the signature,
  `update.json` and the package. The app has kept these from the download.
- The signature has to be by a key in `PUBLIC_KEYS`, as the helper itself was built with. The
  version has to be newer than the one the package manager has on record, asked again right
  before each try.
- It works out the kind of package and the tool from the computer. The name, length and checksum
  have to be those of the signed list. The package is checked in memory and then written to a
  folder that only root can open.
- The password is asked for every time.

Keep it that small. A change to it needs a test for each way of misusing it, in
`crates/update/src/admin/tests.rs` and in `packaging/linux/update-test/misuse.sh`.

If the helper, the policy or the signed list is missing, the app runs its short script with
`/bin/sh`, as versions up to 0.4.0 do. The archive, AppImage and Flatpak have no helper.
A version signed by mistake or with a flaw can still be installed over an older one by
anybody who has kept it, until something newer is there. So publish a newer one rather than
only taking a release away.

**Updating packages** goes through every case twice: from the released package, and from one
of the same version made from this source, which has the helper.

## The signing key

Make it once, on a computer you trust:

```sh
cargo run -p nexmap-update --example signing -- new-key ~/nexmap-update.key
```

It prints the public key, which goes in `PUBLIC_KEYS` in `crates/update/src/lib.rs`,
and the command that stores the private key as the secret `UPDATE_SIGNING_KEY`. Keep a
copy of the private key offline and never commit it. Anyone who has it can sign an
update. If it is lost, everyone has to get the next version by hand.

The secret belongs to the GitHub environment `release`, which only tags such as `v1.2.3`
may use, and nowhere else. Two small jobs see it: one checks before anything is built
that it belongs to a key in the source, and one signs. Both use only
`packaging/release/sign.sh` and openssl. Neither may run cargo or anything that was
built, because whatever runs beside the key could take it. Another job then checks the
signature the way the app does.

To change keys, add the new public key beside the old one and release that, still
signed with the old key. After that, change the secret. Remove the old key once most
people have a version that knows the new one.
