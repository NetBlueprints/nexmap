# The catalogue of services

[`crates/services/catalogue.txt`](../crates/services/catalogue.txt) lists the kinds of service that
homes and offices run. NexMap uses it to find a service by a few letters, and to suggest its ports and
what it needs. It never fills anything in without saying that it is a suggestion.

## Rules

- **Facts come from the project's own documentation**, read by the person who adds them, and written in
  our own words. Never copy a list, a database, a collection of templates or a description. The page goes into
  [`sources.txt`](../crates/services/sources.txt). Port numbers of a general kind, such as a mail server, are
  those of the IANA register.
- **Leave out what you could not check.** An empty field is right, and a guess is not.
- **Names as their makers spell them**, as plain text and only to say what something is. No logos, here or
  in the app. Nothing may suggest that a maker supports NexMap.
- **A slug never changes** once it is released, because files hold it. Each is in
  [`slugs.txt`](../crates/services/slugs.txt), and a test fails when one is gone.

## An entry

```text
[jellyseerr]
name = Seerr
what = Lets the household ask for films and series.
also = overseerr, requests
is = web-app
port = 5055/tcp Web pages
needs = jellyfin | plex | emby
likes = sonarr
runs = container
```

| Field | Holds |
| --- | --- |
| `what` | What it does, in one plain sentence |
| `also` | What else people type to find it |
| `is` | General kinds it can stand in for, such as `database` |
| `port` | A number or a range, `tcp` or `udp`, and what it is for. As it is before anybody changes it |
| `needs` | What it does not run without. Any one of those with a bar between them will do |
| `likes` | What it does more with |
| `runs` | `container`, `program`, `role` (part of a system), `system` (of its own) or `cloud` |

A line of `sources.txt` is the slug, `ports`, `needs` or `runs`, and the page, with tabs between them.
The tests check that every fact has a page, that every slug that is named exists, and that every line is read.
