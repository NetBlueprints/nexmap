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
5. On the day of the release, set the `date` of the version in
   `packaging/linux/xyz.nexmap.NexMap.metainfo.xml` to that day, in the last commit before the
   tag. Software centres on Linux show it.
6. Push a tag such as `v1.2.3`. The release workflow builds everything and leaves a
   draft release. If you push the tag again, the draft gets the new files. A release that
   is published already is left alone.
7. Read the draft and publish it. From then on the app offers it to people.
8. Look at the run of **Updating packages** that this starts. It updates an older released
   package to the new one on Ubuntu, Debian, Fedora, openSUSE and Arch, once by the app's own
   window and once for each thing that can go wrong. It uses only what anyone can download
   and has no access to the key. Its pictures are kept with the run. Start it by hand to
   begin from another version. **Updating on Windows and Mac** starts with it, and does the same
   for the installer and the disk image. Its pictures are worth a look: they show the
   app as people on those systems see it.

9. Send the version to the Microsoft Store, as below.

## The Microsoft Store

The release workflow makes `nexmap-1.2.3-windows-x86_64-store.msix` from the same `nexmap.exe` as
the installer, in the job **Microsoft Store**, and keeps it with the run as `store-Windows-X64`. It is
not on the release page: it is not signed, because the Store signs it, so Windows would refuse it.

Once, before the first version:

1. Partner Center says under **Product identity** what the package has to be called. Put
   `Package/Identity/Name`, `Package/Identity/Publisher` and
   `Package/Properties/PublisherDisplayName` in
   [`identity.json`](../packaging/windows/store/identity.json), letter for letter. Never change the name or
   the publisher afterwards: Windows would take it for another app. While the placeholders are
   there, the job fails for a tag and the rest of the release goes on.

With every version:

1. The job has to be green. It checks the manifest, that nothing is in the package that does not
   belong there, and that it asks for `runFullTrust` and nothing else.
2. Run Microsoft's own check over it on a Windows computer where the package opens, and keep the
   report. It comes with the Windows SDK, and needs an administrator who is at the screen:
   `appcert test -appxpackagepath <file> -reportoutputpath <report.xml>`. For this the package has to be
   signed with a certificate that only that computer trusts, and whose subject is the publisher. The
   result has to be PASS. The optional test **Blocked executables** fails, because NexMap can open the
   browser and the Explorer and names shells in what it knows about gear. Windows in S mode may stop
   those, and nothing else depends on it.
3. Publish the release on GitHub first. Whoever has both an installed NexMap and the one from the
   Store then gets both at about the same time. That matters when the catalogue has changed, because
   the older one cannot read it any more.
4. In Partner Center choose **Update**, put the new package in the place of the old one, write what is new
   from `CHANGELOG.md` in at most 1,500 characters, and submit it. The other pages stay as they are,
   unless a new capability is asked for.

The Store wants the first number to be more than 0 and the fourth to be 0, so its number is one
higher in front: 0.5.0 is 1.5.0.0 and 1.0.0 will be 2.0.0.0. A lower number than the last cannot be
sent. To take a bad version back, send a newer one.

`packaging/windows/store/icons.sh` draws the tiles again when `icon.svg` or `document.svg` has changed.
The package is refused if they are out of date.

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
