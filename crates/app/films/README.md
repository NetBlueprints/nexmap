# The short films

Each `.film` file here is the script of one short film for the user guide. The films are the real app, driven through its own window off screen: nothing is drawn afterwards that the app does not do. What is added is the mouse, a ring at each press, the keys, a line of words, and the camera.

They follow one invented office, Harbour Street, from an empty page to a cabled rack. Each film begins where the one before it ends.

## Make them again

You need [ffmpeg](https://ffmpeg.org) with x264, SVT-AV1 and WebP on the path, and a graphics card or a software driver for one.

```sh
cargo run --profile film -p nexmap-app --features frames --example film -- ~/films
```

This makes every film in dark and in light. For one of them, `--only 1-first-network --look dark`. While writing a script:

| Option | What you get |
| --- | --- |
| `--stills 0.5` | A picture for each half second, and no film |
| `--draft` | A quick MP4 only |
| `--names` | What there is to point at where the film ends |
| `--as-it-is` | Nothing sudden is made softer than the app shows it, to judge its motion |
| `--motion subtle` | Another choice for motion than Full: `subtle` or `off` |
| `--keep` | The frames without loss too, to try encoders on |

For each film there are `NAME-dark` and `NAME-light` as `.mp4` (H.264), `.webm` (AV1) and `.webp` (the still picture), a picture for each step, `NAME-dark.cover.webp` for the guide on GitHub, and `NAME.vtt` and `NAME.json` with its words. The number at the front of a script only puts it in order.

The films are too large for this repository. Never commit them.

`cargo test -p nexmap-app --test films` plays every script without drawing. It fails, with the file and the line, when the app no longer has what a step points at.

## Write one

A line is one step. `#` begins a note.

| Step | What it does |
| --- | --- |
| `title`, `about` | Its name, and one sentence about it |
| `after NAME` | The film whose end is its beginning |
| `off`, `on` | What is between them happens before the film begins |
| `say WORDS` | The line below the picture. It stays long enough to be read. |
| `look TARGET 1.5` | Goes that much closer. `look all` goes back. |
| `click`, `double`, `menu`, `point TARGET` | Click, double-click, right-click, or only go there |
| `drag TARGET to TARGET` | With more than one `to`, by way of the others |
| `drop FILE on TARGET` | Brings a file that lies beside the script in from outside the window |
| `scroll TARGET by 0,-300` | Turns the wheel |
| `zoom TARGET by 150` | Holds Ctrl and turns the wheel |
| `key ctrl-k` | Presses keys, and shows them |
| `type TEXT` | Types |
| `copy TEXT` | Puts text on the clipboard, as if it was copied elsewhere. ` / ` begins a new line. |
| `wait 0.5` | Seconds |
| `poster` | This moment is the still picture |
| `check links 5` | Stops when there are not so many `devices`, `links`, `subnets`, `addresses`, `racks`, `racked` devices, `cables`, `modules`, `parts`, `failed` devices, open `tasks` or things that are `placed` on a floor |

A target is one of these. Add ` + 0,40` to any of them for so many pixels to the right and down.

| Target | What it is |
| --- | --- |
| `library-switch` | The name a tour or a test knows it by, or the id of a button. Give something new a name with `tour::mark`. |
| `fix-*` | The first whose id begins like this |
| `"Search gear"` | What a screen reader calls it |
| `device:SW-1` | A device by its name: on the diagram, in the rack, on a floor, or waiting for a place |
| `rack:Rack 1` | A rack by its name, on a floor or waiting for a place on one |
| `port:SW-1/Gi1/0/1` | A port |
| `link:FW-1/SW-1` | The middle of a link |
| `unit:9` | A unit of the rack at hand |
| `place:0,120` | A place on the drawing or on the floor |
| `part:0.5,0.3` | So far across and down the window |

## Keep them calm

- One thing to learn in each, in 25 to 60 seconds. A whole job, such as number 16, may take 90.
- Say it first, then do it. Move the camera seldom: one place that suits several steps is better than three.
- What is pressed has to be in the picture. The tool stops when it is not.
- A window that opens at once comes softly over a sixth of a second. That is the one change to what the app shows.
- Invented names and documentation addresses only.
