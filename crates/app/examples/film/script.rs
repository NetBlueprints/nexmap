//! What a film is made from: a text file with one step on each line.
//!
//! ```text
//! title Draw your first network
//! after 1-first-network
//!
//! say Everything you can draw is in this list.
//! look library-switch 1.6
//! drag library-switch to 0,120
//! key c
//! ```
//!
//! `crates/app/films/README.md` explains every step.

use std::{
    fmt,
    path::{Path, PathBuf},
};

/// The whole film.
pub const SIZE: (usize, usize) = (1920, 1080);
/// The font of the app.
pub const SANS: &[u8] = include_bytes!("../../assets/fonts/Geist-Medium.ttf");
/// How large words are.
pub const WORDS: f32 = 38.;
/// Where the words begin, and as far from the other side the keys end.
pub const EDGE: f32 = 52.;

/// How wide a line of words is in a film.
pub fn width(text: &str, size: f32) -> f32 {
    let Ok(face) = ttf_parser::Face::parse(SANS, 0) else { return 0. };
    let units = f32::from(face.units_per_em());
    let advance = |c| face.glyph_index(c).and_then(|g| face.glyph_hor_advance(g)).unwrap_or(0);
    text.chars().map(|c| f32::from(advance(c))).sum::<f32>() / units * size
}

/// Whether words leave room for keys beside them.
pub fn fits(words: &str) -> bool {
    width(words, WORDS) <= SIZE.0 as f32 - 2. * EDGE - 330.
}

/// Something on the screen.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// By the name the tours and the tests know it by.
    Id(String),
    /// By what a screen reader says it is.
    Label(String),
    /// A device by its name, on whichever side is showing.
    Device(String),
    /// A rack by its name, on a floor or waiting for a place on one.
    Rack(String),
    /// A port by the name of its device and its own, in the racks or in the window with parts.
    Port(String, String),
    /// The middle of the link between two devices.
    Link(String, String),
    /// A unit of the rack at hand.
    Unit(i32),
    /// A place on the drawing or on the floor, in its own units.
    Place(f64, f64),
    /// So far across and down the window, from 0 to 1.
    Part(f32, f32),
    /// Another target, and so many pixels from it.
    From(Box<Target>, f32, f32),
}

/// What there can be so many of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count {
    Devices,
    Links,
    Subnets,
    Addresses,
    Racks,
    Racked,
    Cables,
    Modules,
    Parts,
    Failed,
    /// Tasks that are not done.
    Tasks,
    /// What stands on a floor.
    Placed,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// From here on it is filmed, or not. What is not filmed goes by at once.
    Film(bool),
    Say(String),
    /// Closer to something, or back out to all of the window.
    Look(Option<Target>, f64),
    Point(Target),
    /// How often, and whether with the right button.
    Click(Target, usize, bool),
    /// From the first, by way of the others, to the last.
    Drag(Vec<Target>),
    /// A file that lies beside the script comes in from outside the window, and is let go there.
    Drop(PathBuf, Target),
    Scroll(Target, f32, f32),
    /// Ctrl and the wheel, over something: so many pixels up, or down with a minus.
    Zoom(Target, f32),
    Key(String),
    Type(String),
    /// Text that was copied somewhere else, such as rows of a spreadsheet.
    Copy(String),
    /// Seconds.
    Wait(f32),
    /// The picture that stands for the film.
    Poster,
    /// Stops when there are not so many.
    Check(Count, usize),
}

pub struct Film {
    /// The name of its file.
    pub name: String,
    pub title: String,
    /// One sentence for people who have not seen it.
    pub about: String,
    /// The film whose end is the beginning of this one.
    pub after: Option<String>,
    /// Each with the line it is on.
    pub steps: Vec<(usize, Step)>,
}

impl Film {
    /// Its name without the number that puts it in its place, for addresses that stay when
    /// a film moves.
    pub fn slug(&self) -> &str {
        self.name.split_once('-').map_or(&self.name, |(_, rest)| rest)
    }
}

/// What is wrong with a script, and where.
#[derive(Debug, PartialEq)]
pub struct Wrong {
    pub line: usize,
    pub what: String,
}

impl fmt::Display for Wrong {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.what)
    }
}

impl std::error::Error for Wrong {}

/// Reads every film in a folder, in the order of their names.
pub fn all(folder: &Path) -> Result<Vec<Film>, Box<dyn std::error::Error>> {
    let mut films = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "film") {
            let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(&path)?;
            let mut film = read(&name, &text).map_err(|wrong| format!("{name}.film, {wrong}"))?;
            for (_, step) in &mut film.steps {
                if let Step::Drop(file, _) = step {
                    *file = folder.join(&*file);
                }
            }
            films.push(film);
        }
    }
    let place = |f: &Film| f.name.split('-').next().and_then(|n| n.parse::<u32>().ok());
    films.sort_by(|a, b| (place(a), &a.name).cmp(&(place(b), &b.name)));
    Ok(films)
}

pub fn read(name: &str, text: &str) -> Result<Film, Wrong> {
    let (mut title, mut about, mut after, mut steps) = (None, None, None, Vec::new());
    for (index, line) in text.lines().enumerate() {
        let (line_number, line) = (index + 1, line.trim());
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        let rest = rest.trim();
        let step = match word {
            "title" => {
                title = Some(rest.to_owned());
                continue;
            }
            "about" => {
                about = Some(rest.to_owned());
                continue;
            }
            "after" => {
                after = Some(rest.to_owned());
                continue;
            }
            _ => step(word, rest),
        };
        steps.push((line_number, step.map_err(|what| Wrong { line: line_number, what })?));
    }
    let missing = |what: &str| Wrong { line: 1, what: format!("it has no {what}") };
    Ok(Film {
        name: name.to_owned(),
        title: title.ok_or_else(|| missing("title"))?,
        about: about.ok_or_else(|| missing("about"))?,
        after,
        steps,
    })
}

fn step(word: &str, rest: &str) -> Result<Step, String> {
    let nothing = |step: Step| match rest {
        "" => Ok(step),
        more => Err(format!("{word} takes nothing, but there is {more}")),
    };
    Ok(match word {
        "off" => nothing(Step::Film(false))?,
        "on" => nothing(Step::Film(true))?,
        "poster" => nothing(Step::Poster)?,
        "say" if rest.is_empty() => return Err("say what?".into()),
        "say" => Step::Say(rest.to_owned()),
        "type" => Step::Type(rest.to_owned()),
        "key" => Step::Key(rest.to_owned()),
        "copy" => Step::Copy(rest.replace(" / ", "\n")),
        "wait" => Step::Wait(number(rest)?),
        "look" if rest == "all" => Step::Look(None, 1.),
        "look" => {
            let (target, closer) = rest.rsplit_once(' ').ok_or("look at what, and how close?")?;
            Step::Look(Some(target.parse()?), f64::from(number(closer)?))
        }
        "point" => Step::Point(rest.parse()?),
        "click" => Step::Click(rest.parse()?, 1, false),
        "double" => Step::Click(rest.parse()?, 2, false),
        "menu" => Step::Click(rest.parse()?, 1, true),
        "drag" => {
            let stops: Vec<Target> = rest.split(" to ").map(str::parse).collect::<Result<_, _>>()?;
            if stops.len() < 2 {
                return Err("drag it to what?".into());
            }
            Step::Drag(stops)
        }
        "drop" => {
            let (file, target) = rest.split_once(" on ").ok_or("drop it on what?")?;
            Step::Drop(file.into(), target.parse()?)
        }
        "scroll" => {
            let (target, by) = rest.rsplit_once(" by ").ok_or("scroll by how much?")?;
            let (x, y) = pair(by)?;
            Step::Scroll(target.parse()?, x, y)
        }
        "zoom" => {
            let (target, by) = rest.rsplit_once(" by ").ok_or("zoom by how much?")?;
            Step::Zoom(target.parse()?, number(by)?)
        }
        "check" => {
            let (what, count) = rest.split_once(' ').ok_or("check how many?")?;
            let what = match what {
                "devices" => Count::Devices,
                "links" => Count::Links,
                "subnets" => Count::Subnets,
                "addresses" => Count::Addresses,
                "racks" => Count::Racks,
                "racked" => Count::Racked,
                "cables" => Count::Cables,
                "modules" => Count::Modules,
                "parts" => Count::Parts,
                "failed" => Count::Failed,
                "tasks" => Count::Tasks,
                "placed" => Count::Placed,
                other => return Err(format!("nothing is known about {other}")),
            };
            Step::Check(what, count.parse().map_err(|_| format!("{count} is not a number"))?)
        }
        other => return Err(format!("there is no step called {other}")),
    })
}

fn number(text: &str) -> Result<f32, String> {
    text.trim().parse().ok().filter(|n: &f32| n.is_finite()).ok_or_else(|| format!("{text} is not a number"))
}

fn pair(text: &str) -> Result<(f32, f32), String> {
    let (a, b) = text.split_once(',').ok_or_else(|| format!("{text} is not two numbers"))?;
    Ok((number(a)?, number(b)?))
}

impl std::str::FromStr for Target {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let text = text.trim();
        // Something else, and so many pixels from it.
        if let Some((from, by)) = text.rsplit_once(" + ") {
            let (x, y) = pair(by)?;
            return Ok(Self::From(Box::new(from.parse()?), x, y));
        }
        if let Some(label) = text.strip_prefix('"') {
            let label = label.strip_suffix('"').ok_or("the label does not end")?;
            return Ok(Self::Label(label.to_owned()));
        }
        let two = |rest: &str| {
            let (a, b) = rest.split_once('/').ok_or_else(|| format!("{rest} is not two names"))?;
            Ok::<_, String>((a.to_owned(), b.to_owned()))
        };
        Ok(match text.split_once(':') {
            Some(("device", name)) => Self::Device(name.to_owned()),
            Some(("rack", name)) => Self::Rack(name.to_owned()),
            Some(("port", rest)) => {
                let (device, port) = two(rest)?;
                Self::Port(device, port)
            }
            Some(("link", rest)) => {
                let (a, b) = two(rest)?;
                Self::Link(a, b)
            }
            Some(("unit", rest)) => Self::Unit(rest.parse().map_err(|_| format!("{rest} is not a unit"))?),
            Some(("place", rest)) => {
                let (x, y) = pair(rest)?;
                Self::Place(x.into(), y.into())
            }
            Some(("part", rest)) => {
                let (x, y) = pair(rest)?;
                Self::Part(x, y)
            }
            Some((kind, _)) => return Err(format!("nothing is pointed at by {kind}")),
            None if text.is_empty() => return Err("at what?".into()),
            None => Self::Id(text.to_owned()),
        })
    }
}
