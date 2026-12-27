//! Makes the short films of the guide from their scripts in `crates/app/films`: the real
//! app, off screen, frame after frame. Needs ffmpeg on the path. See the README there.
//!
//! `cargo run --profile film -p nexmap-app --features frames --example film -- <folder> [options]`
//!
//! - `--only 1-first-network`: this film and no other
//! - `--look dark` or `--look light`: not both
//! - `--stills 0.5`: a picture each half second and no film, to look through
//! - `--draft`: only a quick MP4
//! - `--keep`: the frames as they were drawn too, in a very large file, to try encoders on
//! - `--scripts <folder>`: scripts from somewhere else than `crates/app/films`
//! - `--as-it-is`: nothing sudden is made softer than the app shows it, to judge its motion
//! - `--motion subtle`: with another choice for motion than Full, `off` or `subtle`
//! - `--names`: no film, only what a script could point at where it ends

mod picture;
mod player;
mod script;

use std::{
    io::Write as _,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    thread::JoinHandle,
};

use gpui_kit::{
    AnyWindowHandle, HeadlessAppContext, component::ThemeMode, platform::current_headless_renderer,
};
use image::RgbaImage;
use nexmap_app::{assets::Assets, settings::Motion, theme};

use self::{
    picture::{Painter, Shown},
    player::{Made, Moment, Player, RATE, WINDOW},
    script::{Film, SIZE, Step},
};

type Error = Box<dyn std::error::Error>;

/// Encoders and painters together leave room for other work on the computer.
const THREADS: usize = 5;

struct Wanted {
    folder: PathBuf,
    only: Option<String>,
    looks: Vec<ThemeMode>,
    stills: Option<f32>,
    draft: bool,
    keep: bool,
    names: bool,
    as_it_is: bool,
    motion: Motion,
    scripts: PathBuf,
}

fn wanted() -> Result<Wanted, Error> {
    let mut args = std::env::args().skip(1);
    let folder =
        args.next().ok_or("usage: film <folder> [--only NAME] [--look dark] [--stills 0.5] [--draft]")?;
    let mut wanted = Wanted {
        folder: folder.into(),
        only: None,
        looks: vec![ThemeMode::Dark, ThemeMode::Light],
        stills: None,
        draft: false,
        keep: false,
        names: false,
        as_it_is: false,
        motion: Motion::Full,
        scripts: Path::new(env!("CARGO_MANIFEST_DIR")).join("films"),
    };
    while let Some(option) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{option} needs something after it"));
        match option.as_str() {
            "--only" => wanted.only = Some(value()?),
            "--look" => {
                wanted.looks = vec![if value()? == "light" { ThemeMode::Light } else { ThemeMode::Dark }];
            }
            "--stills" => wanted.stills = Some(value()?.parse()?),
            "--draft" => wanted.draft = true,
            "--keep" => wanted.keep = true,
            "--scripts" => wanted.scripts = value()?.into(),
            "--names" => wanted.names = true,
            "--as-it-is" => wanted.as_it_is = true,
            "--motion" => {
                wanted.motion = match &*value()? {
                    "off" => Motion::Off,
                    "subtle" => Motion::Subtle,
                    _ => Motion::Full,
                };
            }
            other => return Err(format!("there is no option {other}").into()),
        }
    }
    Ok(wanted)
}

fn main() -> Result<(), Error> {
    let wanted = wanted()?;
    std::fs::create_dir_all(&wanted.folder)?;
    let films = script::all(&wanted.scripts)?;
    for film in films.iter().filter(|f| wanted.only.as_ref().is_none_or(|name| f.name == *name)) {
        for look in &wanted.looks {
            make(film, &films, *look, &wanted)?;
        }
    }
    Ok(())
}

/// The films that come before this one, the first one first.
fn before<'a>(film: &Film, films: &'a [Film]) -> Result<Vec<&'a Film>, Error> {
    let (mut chain, mut after) = (Vec::new(), film.after.clone());
    while let Some(name) = after {
        let earlier =
            films.iter().find(|f| f.name == name).ok_or_else(|| format!("no film is called {name}"))?;
        if chain.len() > films.len() {
            return Err("the films go round in a circle".into());
        }
        after = earlier.after.clone();
        chain.push(earlier);
    }
    chain.reverse();
    Ok(chain)
}

fn make(film: &Film, films: &[Film], look: ThemeMode, wanted: &Wanted) -> Result<(), Error> {
    for (line, step) in &film.steps {
        if let Step::Say(words) = step
            && !script::fits(words)
        {
            return Err(format!("{}.film, line {line}: too long for one line of a film", film.name).into());
        }
    }
    let started = std::time::Instant::now();
    let word = if look.is_dark() { "dark" } else { "light" };
    let name = format!("{}-{word}", film.slug());
    let text = Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new(theme::SANS));
    // As sharp as the film when it is this many times as close.
    let scale = SIZE.0 as f32 * 2.4 / WINDOW.0;
    let mut player = Player::new(look, text, Arc::new(Assets), current_headless_renderer, scale)?;
    player.set_motion(wanted.motion);
    for earlier in before(film, films)? {
        player.play(earlier, None)?;
    }

    if wanted.names {
        player.play(film, None)?;
        println!("{}", player.names()?);
        return Ok(());
    }

    let mut reel = Reel::new(&wanted.folder, &name, look.is_dark(), wanted.stills)?;
    reel.as_it_is = wanted.as_it_is;
    let made = {
        let mut viewer = |cx: &mut HeadlessAppContext, window: AnyWindowHandle, moment: Moment| {
            reel.add(cx.capture_screenshot(window)?, moment)
        };
        player.play(film, Some(&mut viewer))?
    };
    let raw = reel.finish()?;
    println!("{name}: {:.1} s, drawn in {:.0?}", made.frames as f32 / RATE as f32, started.elapsed());
    let Some(raw) = raw else { return Ok(()) };
    finish(film, &made, &raw, &wanted.folder, &name, wanted.draft)?;
    if !wanted.keep {
        std::fs::remove_file(&raw)?;
    }
    println!("{name}: ready after {:.0?}", started.elapsed());
    Ok(())
}

// ---- frames ------------------------------------------------------------------

type Work = (Shown, Moment);

/// How many frames something that is suddenly there takes to come. A window that opens
/// between one frame and the next is quick on a desk, and a blow on the eye in a film.
const SOFTLY: usize = 11;
/// How much of the picture has to change at once for that, from 0 to 255 on average.
const SUDDEN: f32 = 0.6;

/// How much of something sudden is there after so many frames.
fn over(frames: usize) -> f32 {
    player::ease(frames as f64 / (SOFTLY + 1) as f64) as f32
}

/// A picture on the way from one to another.
fn mixed(from: &RgbaImage, to: &RgbaImage, share: f32) -> RgbaImage {
    let mut picture = to.clone();
    for (to, from) in picture.iter_mut().zip(from.as_raw()) {
        *to = (f32::from(*to) * share + f32::from(*from) * (1. - share) + 0.5) as u8;
    }
    picture
}

/// How different two pictures are, on average. It looks at one pixel in many.
fn difference(a: &RgbaImage, b: &RgbaImage) -> f32 {
    let (a, b) = (a.as_raw(), b.as_raw());
    let (mut sum, mut count) = (0_u64, 0_u64);
    // Not a divisor of the width, so that it is not the same columns in every row.
    for (a, b) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0).step_by(37) {
        sum += a.iter().zip(b).take(3).map(|(a, b)| u64::from(a.abs_diff(*b))).sum::<u64>();
        count += 3;
    }
    sum as f32 / count.max(1) as f32
}

struct Waiting {
    picture: Arc<RgbaImage>,
    moment: Moment,
    before: Option<Arc<RgbaImage>>,
    /// How much of it is not as in the frame before.
    changed: f32,
}

/// Puts frames together on several threads, and hands them on in their order.
struct Reel {
    painters: Vec<(SyncSender<Work>, JoinHandle<()>)>,
    writer: JoinHandle<Result<(), String>>,
    last: Option<Arc<RgbaImage>>,
    /// The newest frame. What is done with it depends on the one after it.
    waiting: Option<Waiting>,
    /// How much changed from the frame before the last to the last.
    changed: f32,
    /// What goes as something else comes, and since which frame.
    going: Option<(Arc<RgbaImage>, usize)>,
    as_it_is: bool,
    count: usize,
    raw: Option<PathBuf>,
}

impl Reel {
    fn new(folder: &Path, name: &str, dark: bool, stills: Option<f32>) -> Result<Self, Error> {
        let options = picture::options();
        let mut painters = Vec::new();
        let mut painted: Vec<Receiver<Vec<u8>>> = Vec::new();
        for _ in 0..THREADS {
            let (sender, work) = sync_channel::<Work>(2);
            let (done, frames) = sync_channel(2);
            let mut painter = Painter::new(dark, options.clone());
            let thread = std::thread::spawn(move || {
                for (window, moment) in work {
                    if done.send(painter.paint(&window, &moment)).is_err() {
                        break;
                    }
                }
            });
            painters.push((sender, thread));
            painted.push(frames);
        }
        let raw = stills.is_none().then(|| folder.join(format!("{name}.raw.mkv")));
        let mut sink = match (&raw, stills) {
            (Some(raw), _) => Sink::Film(encoder(raw)?),
            (None, every) => {
                let folder = folder.join(name);
                std::fs::create_dir_all(&folder)?;
                Sink::Stills(folder, ((every.unwrap_or(1.) * RATE as f32) as usize).max(1))
            }
        };
        let writer = std::thread::spawn(move || {
            for count in 0.. {
                let Ok(frame) = painted[count % THREADS].recv() else { break };
                sink.add(count, frame).map_err(|e| e.to_string())?;
            }
            sink.finish().map_err(|e| e.to_string())
        });
        Ok(Self {
            painters,
            writer,
            last: None,
            waiting: None,
            changed: 0.,
            going: None,
            as_it_is: false,
            count: 0,
            raw,
        })
    }

    fn add(&mut self, picture: RgbaImage, moment: Moment) -> Result<(), Error> {
        // Most frames are the same but for the mouse: one picture is enough for them.
        let picture = match &self.last {
            Some(last) if **last == picture => last.clone(),
            _ => Arc::new(picture),
        };
        let before = self.last.replace(picture.clone());
        let changed = match &before {
            Some(last) if !Arc::ptr_eq(last, &picture) => difference(last, &picture),
            _ => 0.,
        };
        let frame = Waiting { picture, moment, before, changed };
        match self.waiting.replace(frame) {
            Some(earlier) => self.put(earlier, changed),
            None => Ok(()),
        }
    }

    /// Hands a frame to a painter, once it is known how much the next one changes.
    fn put(&mut self, frame: Waiting, next: f32) -> Result<(), Error> {
        let Waiting { picture, moment, before, changed } = frame;
        // What moves by itself changes as much from each frame to the next. A list that gets
        // shorter with each letter would only be a blur, unless much of it goes at once.
        let least = if moment.typing { 3. } else { SUDDEN };
        let alone = !self.as_it_is && changed > 2.5 * self.changed && changed > 2.5 * next;
        self.changed = changed;
        if let Some(before) = before.filter(|_| changed > least && alone) {
            // Something may be coming already. It goes on from what is seen of that.
            let seen = match self.going.take() {
                Some((earlier, since)) if self.count - since < SOFTLY => {
                    Arc::new(mixed(&earlier, &before, over(self.count - since)))
                }
                _ => before,
            };
            self.going = Some((seen, self.count));
        }
        self.going.take_if(|(_, since)| self.count - *since >= SOFTLY);
        let going = self.going.as_ref().map(|(before, since)| (before.clone(), over(self.count - since + 1)));
        let painter = &self.painters[self.count % THREADS].0;
        let picture = Shown { now: picture, going };
        painter.send((picture, moment)).map_err(|_| "a frame could not be put together")?;
        self.count += 1;
        Ok(())
    }

    fn finish(mut self) -> Result<Option<PathBuf>, Error> {
        if let Some(last) = self.waiting.take() {
            self.put(last, 0.)?;
        }
        for (sender, thread) in self.painters {
            drop(sender);
            thread.join().map_err(|_| "a frame could not be put together")?;
        }
        self.writer.join().map_err(|_| "the frames could not be kept")??;
        Ok(self.raw)
    }
}

enum Sink {
    Film(Child),
    /// Where to, and one in how many.
    Stills(PathBuf, usize),
}

impl Sink {
    fn add(&mut self, count: usize, frame: Vec<u8>) -> Result<(), Error> {
        match self {
            Self::Film(child) => child.stdin.as_mut().ok_or("ffmpeg takes nothing")?.write_all(&frame)?,
            Self::Stills(folder, every) if count.is_multiple_of(*every) => {
                let picture = image::RgbImage::from_raw(SIZE.0 as u32, SIZE.1 as u32, frame);
                picture.ok_or("half a frame")?.save(folder.join(format!("{count:05}.png")))?;
            }
            Self::Stills(..) => {}
        }
        Ok(())
    }

    fn finish(self) -> Result<(), Error> {
        if let Self::Film(mut child) = self {
            drop(child.stdin.take());
            if !child.wait()?.success() {
                return Err("ffmpeg could not keep the frames".into());
            }
        }
        Ok(())
    }
}

/// Keeps every frame as it is, for the encoders that come after.
fn encoder(to: &Path) -> Result<Child, Error> {
    let size = format!("{}x{}", SIZE.0, SIZE.1);
    let child = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &size])
        .args(["-r", &RATE.to_string(), "-i", "-", "-c:v", "libx264rgb", "-qp", "0"])
        .args(["-preset", "ultrafast", "-threads", "3"])
        .arg(to)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("ffmpeg is needed to make films: {e}"))?;
    Ok(child)
}

// ---- what is given away ------------------------------------------------------

fn ffmpeg(raw: &Path, before: &[&str], after: &[&str], to: &Path) -> Result<(), Error> {
    let done = Command::new("ffmpeg")
        .env("SVT_LOG", "1")
        .args(["-v", "error", "-y"])
        .args(before)
        .arg("-i")
        .arg(raw)
        .args(after)
        .arg(to)
        .status()?;
    if done.success() { Ok(()) } else { Err(format!("ffmpeg could not write {}", to.display()).into()) }
}

fn finish(film: &Film, made: &Made, raw: &Path, folder: &Path, name: &str, draft: bool) -> Result<(), Error> {
    // Said in the file, or some players show the colours of old televisions.
    const COLOURS: &str = "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int";
    const TAGS: [&str; 8] =
        ["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv"];
    let to = |ending: &str| folder.join(format!("{name}.{ending}"));

    let mut h264 = vec!["-vf", COLOURS, "-c:v", "libx264", "-pix_fmt", "yuv420p", "-threads", "6"];
    h264.extend(if draft {
        ["-preset", "veryfast", "-crf", "23"]
    } else {
        ["-preset", "slower", "-crf", "26"]
    });
    h264.extend(["-tune", "animation", "-g", "240", "-movflags", "+faststart"]);
    // What the chips in phones and televisions can play at sixty frames a second.
    h264.extend(["-refs", "4", "-level", "4.2"]);
    h264.extend(TAGS);
    ffmpeg(raw, &[], &h264, &to("mp4"))?;
    if draft {
        return Ok(());
    }

    let mut av1 = vec!["-vf", COLOURS, "-c:v", "libsvtav1", "-pix_fmt", "yuv420p10le", "-preset", "4"];
    av1.extend(["-crf", "36", "-g", "240", "-svtav1-params", "lp=6:tune=0"]);
    av1.extend(TAGS);
    ffmpeg(raw, &[], &av1, &to("webm"))?;

    let webp = ["-c:v", "libwebp", "-quality", "86", "-compression_level", "6"];
    let one = |frame: u64, filter: &str, to: &Path| {
        let at = format!("{:.4}", (frame as f64 - 0.5).max(0.) / RATE as f64);
        let mut after = vec!["-frames:v", "1", "-vf", filter];
        after.extend(webp);
        ffmpeg(raw, &["-ss", &at], &after, to)
    };
    let poster = made.poster.unwrap_or(made.frames / 2);
    one(poster, "null", &to("webp"))?;
    // One for each thing that is said, when it is done: for people who would rather read.
    for (i, said) in made.said.iter().enumerate() {
        let file = folder.join(format!("{name}-step-{:02}.webp", i + 1));
        one(said.to.saturating_sub(3), "scale=960:-1:flags=lanczos", &file)?;
    }
    // For where a page can only show a picture: with a sign on it that it is a film.
    let sign = folder.join(format!("{name}.sign.png"));
    picture::sign().ok_or("the sign could not be drawn")?.save_png(&sign)?;
    let sign_name = sign.to_string_lossy().into_owned();
    let at = format!("{:.4}", (poster as f64 - 0.5).max(0.) / RATE as f64);
    let laid = "[0]scale=1280:-1:flags=lanczos[film];[film][1]overlay=(W-w)/2:(H-h)/2:format=auto";
    let mut cover = vec!["-i", &sign_name, "-filter_complex", laid, "-frames:v", "1"];
    cover.extend(webp);
    ffmpeg(raw, &["-ss", &at], &cover, &to("cover.webp"))?;
    std::fs::remove_file(&sign)?;

    // Words and times are the same in dark and in light.
    std::fs::write(folder.join(format!("{}.vtt", film.slug())), captions(made))?;
    std::fs::write(folder.join(format!("{}.json", film.slug())), facts(film, made)?)?;
    Ok(())
}

fn stamp(frame: u64) -> String {
    let thousandths = frame * 1000 / RATE;
    format!("{:02}:{:02}.{:03}", thousandths / 60_000, thousandths / 1000 % 60, thousandths % 1000)
}

/// What is said, for players. The keys are there too, as they are only a picture otherwise.
fn captions(made: &Made) -> String {
    let mut text = "WEBVTT\n".to_owned();
    for said in &made.said {
        let words = said.words.replace('&', "&amp;").replace('<', "&lt;");
        text.push_str(&format!("\n{} --> {}\n{words}\n", stamp(said.from), stamp(said.to)));
        if !said.keys.is_empty() {
            let keys: Vec<&str> = said.keys.iter().map(|k| &**k).collect();
            text.push_str(&format!("[{}]\n", keys.join(", ")));
        }
    }
    text
}

/// What a page needs to know about a film before anybody plays it.
fn facts(film: &Film, made: &Made) -> Result<String, Error> {
    let said: Vec<_> = made
        .said
        .iter()
        .map(|s| {
            serde_json::json!({
                "at": s.from as f32 / RATE as f32,
                "words": &*s.words,
                "keys": s.keys.iter().map(|k| &**k).collect::<Vec<_>>(),
            })
        })
        .collect();
    // The step that the still picture is from.
    let still = made.poster.and_then(|at| made.said.iter().position(|s| s.from < at && at <= s.to));
    let facts = serde_json::json!({
        "still": still,
        "title": film.title,
        "about": film.about,
        "seconds": made.frames as f32 / RATE as f32,
        "width": SIZE.0,
        "height": SIZE.1,
        "said": said,
    });
    Ok(serde_json::to_string_pretty(&facts)? + "\n")
}
