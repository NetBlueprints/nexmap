//! Plays a script in the running app: every press and every key goes to the window as it
//! would from a person. Time is counted in frames and nothing looks at a clock, so a film
//! is the same on any computer.

use std::{collections::VecDeque, path::Path, sync::Arc, time::Duration};

use gpui_kit::{
    AnyWindowHandle, AppContext as _, AssetSource, Entity, ExternalPaths, FileDropEvent, HeadlessAppContext,
    InputEvent as _, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    PlatformTextSystem, ScrollDelta, ScrollEvent, component,
    component::ThemeMode,
    point, px, size,
    test::{TestQueryExt as _, TestWindowExt as _},
};
use nexmap_app::{
    editor, home,
    intro::Look,
    rack, settings,
    shell::{self, Shell, Side},
    store::Store,
    tour, transfer,
};
use nexmap_library::{Library, Places};
use nexmap_model::{Document, PortRef};
use serde_json::json;

use super::script::{Count, Film, Step, Target};

type Error = Box<dyn std::error::Error>;
type At = (f32, f32);

pub const RATE: u64 = 60;
/// How far time goes on at once when nobody is looking.
const HURRY: u64 = 6;
/// The window, in its own pixels. As wide as many a laptop, so nothing is left out for
/// want of room, and small enough that its words can be read in a film.
pub const WINDOW: At = (1280., 648.);

/// How things stand in one frame, for whoever draws it.
#[derive(Clone, Default)]
pub struct Moment {
    /// What is seen of the window: left, top and how many times closer.
    pub camera: (f64, f64, f64),
    pub pointer: At,
    /// From 0 to 1: whether the button is down.
    pub held: f32,
    /// Whether a file from outside the window is in the hand.
    pub file: bool,
    /// Whether somebody is typing. What a letter changes is there at once, as on a desk.
    pub typing: bool,
    /// Where it was pressed, and how long ago in seconds.
    pub presses: Vec<(At, f32)>,
    /// What is said, how clearly, and how far below its place.
    pub captions: Vec<(Arc<str>, f32, f32)>,
    /// Keys, how clearly they are seen, and how far down they are.
    pub keys: Vec<(Arc<str>, f32, f32)>,
}

/// Something said, from one frame to another.
pub struct Said {
    pub words: Arc<str>,
    pub from: u64,
    pub to: u64,
    /// The keys pressed meanwhile.
    pub keys: Vec<Arc<str>>,
}

/// What came of filming, besides the pictures.
#[derive(Default)]
pub struct Made {
    pub frames: u64,
    pub poster: Option<u64>,
    pub said: Vec<Said>,
}

/// Is shown every frame that is filmed.
pub type Viewer<'a> = dyn FnMut(&mut HeadlessAppContext, AnyWindowHandle, Moment) -> Result<(), Error> + 'a;

struct Glide {
    from: (f64, f64, f64),
    to: (f64, f64, f64),
    since: u64,
    frames: u64,
}

struct Cap {
    name: Arc<str>,
    since: u64,
    until: u64,
}

pub struct Player {
    cx: HeadlessAppContext,
    window: AnyWindowHandle,
    shell: Entity<Shell>,
    /// Frames since the start, of films and of what is in between.
    now: u64,
    filming: bool,
    camera: (f64, f64, f64),
    glide: Option<Glide>,
    pointer: At,
    down: bool,
    held: f32,
    file: bool,
    typing: bool,
    presses: VecDeque<(At, u64)>,
    caption: Option<(Arc<str>, u64)>,
    leaving: Option<(Arc<str>, u64)>,
    caps: Vec<Cap>,
    made: Made,
    /// Keeps the library's folder until the end.
    _folder: tempfile::TempDir,
}

/// Starts and ends at rest, and is never in a hurry in between.
pub fn ease(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * t * (t * (t * 6. - 15.) + 10.)
}

fn seconds(frames: u64) -> f32 {
    frames as f32 / RATE as f32
}

fn frames(seconds: f32) -> u64 {
    (seconds.max(0.) * RATE as f32).round() as u64
}

/// How long someone needs to read this.
fn reading(words: &str) -> f32 {
    0.9 + words.chars().count() as f32 * 0.052
}

const LEAVES: f32 = 0.2;
const COMES: f32 = 0.32;
const RING: f32 = 0.7;
const CAP: f32 = 1.5;

impl Player {
    /// Opens the app on an empty library, in a folder that goes away again.
    pub fn new(
        mode: ThemeMode,
        text: Arc<dyn PlatformTextSystem>,
        assets: Arc<dyn AssetSource>,
        renderer: impl Fn() -> gpui_kit::Result<Option<Box<dyn gpui_kit::PlatformHeadlessRenderer>>> + 'static,
        scale: f32,
    ) -> Result<Self, Error> {
        let folder = tempfile::tempdir()?;
        let places = Places { data: folder.path().join("data"), library: folder.path().join("designs") };
        let look = if mode.is_dark() { Look::Dark } else { Look::Light };
        let (mut library, _) = Library::open(places.clone())?;
        library.set_setting("profile", &json!({ "look": look.word(), "name": "Robin" }))?;
        library.set_setting("updates", &json!({ "ran": env!("CARGO_PKG_VERSION") }))?;
        drop(library);

        let mut cx = HeadlessAppContext::with_platform(text, assets, renderer);
        cx.allow_parking();
        cx.update(|cx| {
            gpui_kit::init(cx);
            nexmap_app::theme::init(mode, cx);
            editor::init(cx);
            home::init(cx);
            rack::init(cx);
            shell::init(cx);
            transfer::init(cx);
            cx.set_global(rack::Unhurried);
            Store::init(places, cx).map(drop)
        })?;
        let mut shell = None;
        let window = cx.open_window(size(px(WINDOW.0), px(WINDOW.1)), |window, cx| {
            let made = cx.new(|cx| Shell::start(window, cx));
            shell = Some(made.clone());
            cx.new(|cx| component::Root::new(made, window, cx))
        })?;
        cx.simulate_window_scale_factor_change(window.into(), scale);
        let mut player = Self {
            cx,
            window: window.into(),
            shell: shell.ok_or("no window")?,
            now: 0,
            filming: false,
            camera: (0., 0., 1.),
            glide: None,
            pointer: (WINDOW.0 * 0.62, WINDOW.1 * 0.72),
            down: false,
            held: 0.,
            file: false,
            typing: false,
            presses: VecDeque::new(),
            caption: None,
            leaving: None,
            caps: Vec::new(),
            made: Made::default(),
            _folder: folder,
        };
        player.cx.update(|cx| {
            settings::change(cx, |s| {
                s.look = look;
                s.sound = false;
                s.text = settings::TextSize::Large;
                s.motion = settings::Motion::Full;
                s.tours = tour::all().iter().map(|t| t.key.to_owned()).collect();
            });
        });
        player.rest(1., &mut None)?;
        // What was stored has been read by now. A hint for the first time covers what a film shows.
        player.cx.update(|cx| {
            settings::change(cx, |s| {
                s.tours.insert(nexmap_app::running::HINT.to_owned());
                // What the system of this computer says would make another film of it elsewhere.
                s.cable_lengths = settings::CableLengths::Metres;
            });
        });
        Ok(player)
    }

    /// How much moves in the app. It is all of it, unless said otherwise.
    #[allow(dead_code)]
    pub fn set_motion(&mut self, motion: settings::Motion) {
        self.cx.update(|cx| settings::change(cx, |s| s.motion = motion));
    }

    /// Plays a film. Without a viewer it goes by at once, and only what it does is left.
    pub fn play(&mut self, film: &Film, mut viewer: Option<&mut Viewer>) -> Result<Made, Error> {
        self.made = Made::default();
        (self.caption, self.leaving) = (None, None);
        (self.camera, self.glide) = ((0., 0., 1.), None);
        self.caps.clear();
        for (line, step) in &film.steps {
            self.filming = self.filming && viewer.is_some();
            self.step(step, &mut viewer).map_err(|why| format!("{}.film, line {line}: {why}", film.name))?;
        }
        if let Some((words, _)) = self.caption.clone() {
            let shown = self.made.said.last().map_or(0, |s| self.made.frames - s.from);
            self.rest(reading(&words) - seconds(shown), &mut viewer)?;
        }
        self.close_caption();
        self.filming = false;
        Ok(std::mem::take(&mut self.made))
    }

    fn step(&mut self, step: &Step, viewer: &mut Option<&mut Viewer>) -> Result<(), Error> {
        match step {
            Step::Film(on) => {
                self.rest(0.6, viewer)?;
                self.filming = *on && viewer.is_some();
                self.caps.clear();
                self.presses.clear();
            }
            Step::Say(words) => self.say(words, viewer)?,
            Step::Look(target, closer) => {
                let to = match target {
                    Some(target) => {
                        let (x, y) = self.find(target)?;
                        framed(x.into(), y.into(), *closer)
                    }
                    None => (0., 0., 1.),
                };
                self.look(to, viewer)?;
            }
            Step::Point(target) => {
                let to = self.find(target)?;
                self.move_to(to, viewer)?;
            }
            Step::Click(target, count, right) => {
                self.reach(target, viewer)?;
                self.rest(0.12, viewer)?;
                let button = if *right { MouseButton::Right } else { MouseButton::Left };
                for count in 1..=*count {
                    self.press(button, count, viewer)?;
                    self.rest(0.09, viewer)?;
                    self.release(button, count, viewer)?;
                    self.rest(0.09, viewer)?;
                }
                self.rest(0.3, viewer)?;
            }
            Step::Drag(stops) => {
                let mut stops = stops.iter();
                let first = stops.next().ok_or("drag what?")?;
                self.reach(first, viewer)?;
                self.rest(0.14, viewer)?;
                self.press(MouseButton::Left, 1, viewer)?;
                self.rest(0.16, viewer)?;
                for stop in stops {
                    let to = self.find(stop)?;
                    self.in_sight(to)?;
                    self.move_to(to, viewer)?;
                    self.rest(0.12, viewer)?;
                }
                self.release(MouseButton::Left, 1, viewer)?;
                self.rest(0.35, viewer)?;
            }
            Step::Drop(file, target) => self.drop_file(file, target, viewer)?,
            Step::Scroll(target, x, y) => {
                let at = self.find(target)?;
                self.move_to(at, viewer)?;
                self.wheel((*x, *y), Modifiers::default(), 0.9, viewer)?;
                self.rest(0.25, viewer)?;
            }
            Step::Zoom(target, by) => {
                let at = self.find(target)?;
                self.in_sight(at)?;
                self.move_to(at, viewer)?;
                const LASTS: f32 = 1.3;
                self.cap("Ctrl".into(), LASTS + 0.5, viewer)?;
                self.rest(0.24, viewer)?;
                self.wheel((0., *by), Modifiers { control: true, ..Default::default() }, LASTS, viewer)?;
                self.rest(0.4, viewer)?;
            }
            Step::Key(keys) => self.key(keys, viewer)?,
            Step::Type(text) => {
                self.typing = true;
                for (i, letter) in text.chars().enumerate() {
                    let key = Keystroke {
                        key: letter.to_lowercase().to_string(),
                        key_char: Some(letter.to_string()),
                        ..Default::default()
                    };
                    self.cx.update_window(self.window, |_, window, cx| window.dispatch_keystroke(key, cx))?;
                    // As even as a person types, which is not quite.
                    self.rest([0.075, 0.095, 0.08, 0.11, 0.07][i % 5], viewer)?;
                }
                self.typing = false;
                self.rest(0.25, viewer)?;
            }
            Step::Copy(text) => {
                let item = gpui_kit::ClipboardItem::new_string(text.clone());
                self.cx.update(|cx| cx.write_to_clipboard(item));
            }
            Step::Wait(time) => self.rest(*time, viewer)?,
            Step::Poster => self.made.poster = Some(self.made.frames),
            Step::Check(what, wanted) => {
                self.rest(0.1, viewer)?;
                let is = self.count(*what)?;
                if is != *wanted {
                    return Err(format!("there should be {wanted} {what:?}, and there are {is}").into());
                }
            }
        }
        Ok(())
    }

    // ---- time --------------------------------------------------------------

    /// One frame, or several when it is not filmed.
    fn tick(&mut self, viewer: &mut Option<&mut Viewer>) -> Result<(), Error> {
        let nanos = |frame: u64| Duration::from_nanos(frame * 1_000_000_000 / RATE);
        let by = if self.filming { 1 } else { HURRY };
        let before = nanos(self.now);
        self.now += by;
        self.cx.advance_clock(nanos(self.now) - before);
        self.cx.run_until_parked();
        self.cx.update_window(self.window, |_, window, cx| window.simulate_next_frame(cx))?;
        self.cx.run_until_parked();

        if let Some(glide) = &self.glide {
            let t = (self.now - glide.since) as f64 / glide.frames.max(1) as f64;
            self.camera = between(glide.from, glide.to, ease(t));
            if t >= 1. {
                self.glide = None;
            }
        }
        let towards = if self.down { 1. } else { 0. };
        self.held += (towards - self.held) * (1. - 0.72_f32.powi(by as i32));
        if !self.filming {
            return Ok(());
        }
        let moment = self.moment();
        self.made.frames += 1;
        match viewer {
            Some(viewer) => viewer(&mut self.cx, self.window, moment),
            None => Ok(()),
        }
    }

    fn rest(&mut self, time: f32, viewer: &mut Option<&mut Viewer>) -> Result<(), Error> {
        let until = self.now + frames(time);
        while self.now < until {
            self.tick(viewer)?;
        }
        Ok(())
    }

    fn moment(&mut self) -> Moment {
        let now = self.now;
        self.presses.retain(|(_, since)| seconds(now - since) < RING);
        self.caps.retain(|cap| now < cap.until);
        self.leaving.take_if(|(_, since)| seconds(now - *since) >= LEAVES);
        let mut captions = Vec::new();
        if let Some((words, since)) = &self.leaving {
            captions.push((words.clone(), 1. - ease(f64::from(seconds(now - since) / LEAVES)) as f32, 0.));
        }
        if let Some((words, since)) = &self.caption {
            let t = ease(f64::from(seconds(now.saturating_sub(*since)) / COMES)) as f32;
            if now >= *since {
                captions.push((words.clone(), t, 1. - t));
            }
        }
        let keys = self.caps.iter().map(|cap| {
            let (age, left) = (seconds(now - cap.since), seconds(cap.until - now));
            let clear = ease(f64::from((age / 0.16).min(left / 0.28))) as f32;
            // Goes down as it is pressed, and up again.
            let up = if cap.until - cap.since > frames(CAP) { left - 0.3 } else { 0.52 - age };
            let down = ease(f64::from(((age - 0.16) / 0.08).min(up / 0.16))) as f32;
            (cap.name.clone(), clear, down)
        });
        Moment {
            camera: self.camera,
            pointer: self.pointer,
            held: self.held,
            file: self.file,
            typing: self.typing,
            keys: keys.collect(),
            presses: self.presses.iter().map(|(at, since)| (*at, seconds(now - since))).collect(),
            captions,
        }
    }

    // ---- hands -------------------------------------------------------------

    fn send(&mut self, event: gpui_kit::PlatformInput) -> Result<(), Error> {
        self.cx.update_window(self.window, |_, window, cx| {
            window.dispatch_event(event, cx);
        })?;
        Ok(())
    }

    /// Comes back from another window with a file, as the system would bring it.
    fn drop_file(
        &mut self,
        file: &Path,
        target: &Target,
        viewer: &mut Option<&mut Viewer>,
    ) -> Result<(), Error> {
        if !file.exists() {
            return Err(format!("{} is not there", file.display()).into());
        }
        let to = self.find(target)?;
        self.in_sight(to)?;
        self.move_to((to.0, WINDOW.1 - 1.), viewer)?;
        self.rest(0.2, viewer)?;
        let at = |(x, y): At| point(px(x), px(y));
        let paths = ExternalPaths([file.to_owned()].into_iter().collect());
        self.send(FileDropEvent::Entered { position: at(self.pointer), paths }.to_platform_input())?;
        self.file = true;
        self.move_to(to, viewer)?;
        self.rest(0.35, viewer)?;
        self.file = false;
        self.send(FileDropEvent::Submit { position: at(to) }.to_platform_input())?;
        self.send(FileDropEvent::Ended.to_platform_input())?;
        self.rest(0.4, viewer)
    }

    fn pointer_event(&mut self) -> Result<(), Error> {
        if self.file {
            let position = point(px(self.pointer.0), px(self.pointer.1));
            return self.send(FileDropEvent::Pending { position }.to_platform_input());
        }
        let event = MouseMoveEvent {
            position: point(px(self.pointer.0), px(self.pointer.1)),
            pressed_button: self.down.then_some(MouseButton::Left),
            modifiers: Modifiers::default(),
        };
        self.send(event.to_platform_input())
    }

    fn move_to(&mut self, to: At, viewer: &mut Option<&mut Viewer>) -> Result<(), Error> {
        let from = self.pointer;
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let far = dx.hypot(dy);
        if far < 0.5 {
            return self.pointer_event();
        }
        // Far takes longer, but not by as much.
        let share = far * self.camera.2 as f32 / WINDOW.0;
        let time = (0.34 + 0.72 * share.sqrt()).min(1.15) * if self.down { 1.12 } else { 1. };
        let steps = frames(time).max(1);
        // A hand turns about a wrist, so its way is not quite straight.
        let bow = if self.down { 0.02 } else { 0.045 } * -dx.signum();
        let start = self.now;
        while self.now < start + steps {
            let t = ((self.now - start + 1) as f64 / steps as f64).min(1.);
            let t = if self.filming { t } else { ((t * steps as f64 + HURRY as f64) / steps as f64).min(1.) };
            let along = ease(t) as f32;
            let aside = (along * std::f32::consts::PI).sin() * bow;
            self.pointer = (from.0 + dx * along - dy * aside, from.1 + dy * along + dx * aside);
            self.pointer_event()?;
            self.tick(viewer)?;
        }
        self.pointer = to;
        self.pointer_event()
    }

    /// Goes to something. What gives way to the pointer, or moves for a reason of its own
    /// meanwhile, is followed.
    fn reach(&mut self, target: &Target, viewer: &mut Option<&mut Viewer>) -> Result<(), Error> {
        for _ in 0..3 {
            let to = self.find(target)?;
            self.in_sight(to)?;
            if (to.0 - self.pointer.0).hypot(to.1 - self.pointer.1) < 1.5 {
                break;
            }
            self.move_to(to, viewer)?;
        }
        Ok(())
    }

    fn press(
        &mut self,
        button: MouseButton,
        click_count: usize,
        viewer: &mut Option<&mut Viewer>,
    ) -> Result<(), Error> {
        let position = point(px(self.pointer.0), px(self.pointer.1));
        self.down = true;
        if click_count == 1 || self.presses.is_empty() {
            self.presses.push_back((self.pointer, self.now));
        }
        let event = MouseDownEvent { button, position, click_count, ..Default::default() };
        self.send(event.to_platform_input())?;
        self.tick(viewer)
    }

    fn release(
        &mut self,
        button: MouseButton,
        click_count: usize,
        viewer: &mut Option<&mut Viewer>,
    ) -> Result<(), Error> {
        let position = point(px(self.pointer.0), px(self.pointer.1));
        self.down = false;
        let event = MouseUpEvent { button, position, click_count, ..Default::default() };
        self.send(event.to_platform_input())?;
        self.tick(viewer)
    }

    /// Turns the wheel where the pointer is, starting and ending gently.
    fn wheel(
        &mut self,
        (x, y): At,
        modifiers: Modifiers,
        time: f32,
        viewer: &mut Option<&mut Viewer>,
    ) -> Result<(), Error> {
        let position = point(px(self.pointer.0), px(self.pointer.1));
        let steps = frames(time);
        let mut gone = 0.;
        for i in 1..=steps {
            let to = ease(i as f64 / steps as f64) as f32;
            let delta = ScrollDelta::Pixels(point(px(x * (to - gone)), px(y * (to - gone))));
            gone = to;
            self.send(ScrollEvent { position, delta, modifiers, ..Default::default() }.to_platform_input())?;
            if self.filming || i % HURRY == 0 {
                self.tick(viewer)?;
            }
        }
        Ok(())
    }

    /// Shows a key, for so many seconds.
    fn cap(&mut self, name: Arc<str>, lasts: f32, viewer: &mut Option<&mut Viewer>) -> Result<(), Error> {
        // The cap before this one makes room.
        let now = self.now;
        for cap in &mut self.caps {
            cap.until = cap.until.min(now + frames(0.14));
        }
        if !self.caps.is_empty() {
            self.rest(0.14, viewer)?;
        }
        self.caps.push(Cap { name: name.clone(), since: self.now, until: self.now + frames(lasts) });
        if let Some(said) = self.made.said.last_mut().filter(|_| self.filming) {
            said.keys.push(name);
        }
        Ok(())
    }

    fn key(&mut self, keys: &str, viewer: &mut Option<&mut Viewer>) -> Result<(), Error> {
        let os = self.cx.update(|cx| cx.platform_info().os);
        let stroke = Keystroke::parse_with_os(keys, os).map_err(|e| format!("{keys} is not a key: {e}"))?;
        self.cap(named(&stroke).into(), CAP, viewer)?;
        self.rest(0.22, viewer)?;
        self.cx.update_window(self.window, |_, window, cx| window.dispatch_keystroke(stroke, cx))?;
        self.rest(0.45, viewer)
    }

    // ---- words and the camera ------------------------------------------------

    fn close_caption(&mut self) {
        let frame = self.made.frames;
        if let Some(said) = self.made.said.last_mut().filter(|s| s.to == 0) {
            said.to = frame;
        }
    }

    fn say(&mut self, words: &str, viewer: &mut Option<&mut Viewer>) -> Result<(), Error> {
        if !self.filming {
            return Ok(());
        }
        if let Some((before, since)) = self.caption.take() {
            // Nobody should have to hurry with the one before.
            let shown = seconds(self.now.saturating_sub(since));
            self.caption = Some((before.clone(), since));
            self.rest(reading(&before) - shown, viewer)?;
            self.caption = None;
            self.leaving = Some((before, self.now));
        }
        self.close_caption();
        let words: Arc<str> = words.into();
        let since = self.now + if self.leaving.is_some() { frames(LEAVES) } else { 0 };
        self.caption = Some((words.clone(), since));
        let from = self.made.frames;
        self.made.said.push(Said { words, from, to: 0, keys: Vec::new() });
        // Words first, and then what they are about.
        self.rest(0.75, viewer)
    }

    fn look(&mut self, to: (f64, f64, f64), viewer: &mut Option<&mut Viewer>) -> Result<(), Error> {
        let from = self.camera;
        let (a, b) = (middle(from), middle(to));
        let far = (a.0 - b.0).hypot(a.1 - b.1) / f64::from(WINDOW.0) + (to.2 / from.2).ln().abs();
        if far < 0.01 {
            return Ok(());
        }
        let time = (0.95 + 0.6 * far).min(1.6) as f32;
        self.glide = Some(Glide { from, to, since: self.now, frames: frames(time) });
        self.rest(time, viewer)
    }

    /// A step that happens outside the picture is of no use to anyone.
    fn in_sight(&self, (x, y): At) -> Result<(), Error> {
        let (left, top, closer) = self.glide.as_ref().map_or(self.camera, |g| g.to);
        let (x, y) = (f64::from(x) - left, f64::from(y) - top);
        let (w, h) = (f64::from(WINDOW.0) / closer, f64::from(WINDOW.1) / closer);
        if (0. ..=w).contains(&x) && (0. ..=h).contains(&y) {
            return Ok(());
        }
        Err("this happens outside the picture".into())
    }

    /// Has everything drawn again, as marks are only known from a frame that is over.
    fn look_around(&mut self) -> Result<(), Error> {
        for _ in 0..2 {
            self.cx.update_window(self.window, |_, window, _| window.refresh())?;
            self.cx.run_until_parked();
        }
        Ok(())
    }

    /// Everything a script could point at now, by its name and by its label.
    pub fn names(&mut self) -> Result<String, Error> {
        self.look_around()?;
        let mut names: Vec<String> =
            self.cx.update(|cx| tour::names(cx)).iter().map(|n| n.to_string()).collect();
        let more = self.cx.update_window(self.window, |_, window, _| {
            let all = window.elements();
            let seen = all.iter().filter(|e| e.visible());
            seen.map(|e| {
                let label = e.label().map(|l| format!("  \"{l}\"")).unwrap_or_default();
                let id = e.path().last().map(|id| id.to_string()).unwrap_or_default();
                format!("{id}{label}")
            })
            .collect::<Vec<_>>()
        })?;
        names.extend(more);
        for plan in self.document()?.floor_plans.iter() {
            names.push(format!("a floor of {} by {}", plan.width, plan.height));
        }
        Ok(names.join("\n"))
    }

    // ---- finding things ------------------------------------------------------

    fn document(&mut self) -> Result<Document, Error> {
        let shell = self.shell.clone();
        let document = self
            .cx
            .update(|cx| Some(shell.read(cx).diagram()?.read(cx).session().read(cx).document().clone()));
        document.ok_or_else(|| "no design is open".into())
    }

    fn count(&mut self, what: Count) -> Result<usize, Error> {
        let document = self.document()?;
        let devices = || document.devices.iter();
        Ok(match what {
            Count::Devices => document.devices.len(),
            Count::Links => document.links.len(),
            Count::Subnets => document.subnets.len(),
            Count::Addresses => {
                devices().filter(|d| d.management_ip.as_deref().is_some_and(|ip| !ip.is_empty())).count()
            }
            Count::Racks => document.racks.len(),
            Count::Racked => devices().filter(|d| d.rack_id.is_some()).count(),
            Count::Cables => document.rack_cables.len(),
            Count::Modules => {
                devices().flat_map(|d| d.interfaces.iter()).filter(|p| p.module.is_some()).count()
            }
            Count::Parts => devices().map(|d| d.parts.len()).sum(),
            Count::Placed => document.spots.len(),
            Count::Tasks => {
                let shell = self.shell.clone();
                self.cx.update(|cx| shell.read(cx).open_tasks(cx))
            }
            Count::Failed => {
                let shell = self.shell.clone();
                self.cx.update(|cx| shell.read(cx).diagram().map_or(0, |d| d.read(cx).failures(cx)))
            }
        })
    }

    /// Where something is in the window.
    fn find(&mut self, target: &Target) -> Result<At, Error> {
        let at = match target {
            Target::From(from, x, y) => {
                let at = self.find(from)?;
                return Ok((at.0 + x, at.1 + y));
            }
            Target::Part(x, y) => return Ok((WINDOW.0 * x, WINDOW.1 * y)),
            Target::Id(id) => {
                self.look_around()?;
                let marked = self.cx.update(|cx| tour::found(id, cx)).map(|at| at.center());
                let id = id.clone();
                let own = |window: &mut gpui_kit::Window| {
                    // Something with an id of its own at the end: the first of its kind.
                    if let Some(start) = id.strip_suffix('*') {
                        let named = |e: &gpui_kit::test::ElementSnapshot| {
                            e.path().last().is_some_and(|last| last.to_string().starts_with(start))
                        };
                        let all = window.elements();
                        return all.iter().find(|e| e.visible() && named(e)).map(|e| e.bounds().center());
                    }
                    let all = window.find_all(gpui_kit::ElementId::Name(id.into()));
                    all.iter().find(|e| e.visible()).map(|e| e.bounds().center())
                };
                match marked {
                    Some(at) => Some(at),
                    None => self.cx.update_window(self.window, |_, window, _| own(window))?,
                }
            }
            Target::Label(label) => {
                let all: Vec<_> = self.cx.update_window(self.window, |_, window, _| {
                    let all = window.find_all_by_label(label);
                    all.iter().filter(|e| e.visible()).map(|e| e.bounds().center()).collect()
                })?;
                if all.len() > 1 {
                    return Err(format!("{} things are called {label}", all.len()).into());
                }
                all.first().copied()
            }
            Target::Device(_)
            | Target::Rack(_)
            | Target::Port(..)
            | Target::Link(..)
            | Target::Unit(_)
            | Target::Place(..) => self.on_the_drawing(target)?,
        };
        let at = at.ok_or_else(|| format!("{target:?} is not on the screen"))?;
        Ok((at.x.into(), at.y.into()))
    }

    fn on_the_drawing(&mut self, target: &Target) -> Result<Option<gpui_kit::Point<Pixels>>, Error> {
        let document = self.document()?;
        let device = |name: &str| {
            let found = document.devices.iter().find(|d| d.name == name);
            found.ok_or_else(|| {
                let names: Vec<_> = document.devices.iter().map(|d| d.name.as_str()).collect();
                Error::from(format!("no device is called {name}, only {}", names.join(", ")))
            })
        };
        let shell = self.shell.clone();
        let shell = shell
            .read_with(&self.cx, |shell, _| (shell.showing(), shell.diagram(), shell.racks(), shell.parts()));
        let (showing, diagram, racks, parts) = shell;
        let (diagram, in_racks) = (diagram.ok_or("no design is open")?, showing == Some(Side::Racks));
        if showing == Some(Side::Floors) {
            let floors = self.shell.read_with(&self.cx, |shell, _| shell.floors());
            let floors = floors.ok_or("there are no floors")?;
            let thing = match target {
                Target::Place(x, y) => {
                    let at = nexmap_model::Point { x: *x, y: *y };
                    return Ok(Some(floors.read_with(&self.cx, |f, _| f.window_at(at))));
                }
                Target::Device(name) => device(name)?.id.clone(),
                Target::Rack(name) => {
                    let found = document.racks.iter().find(|r| r.name == *name);
                    found.ok_or_else(|| format!("no rack is called {name}"))?.id.clone()
                }
                _ => return Ok(None),
            };
            return Ok(match document.spots.iter().find(|s| s.what.id == thing) {
                Some(spot) => {
                    let at = nexmap_model::Point { x: spot.x, y: spot.y };
                    Some(floors.read_with(&self.cx, |f, _| f.window_at(at)))
                }
                // It waits at the left for its place.
                None => {
                    self.look_around()?;
                    let id = format!("waiting-{}", thing.as_str());
                    self.cx.update(|cx| tour::found(&id, cx)).map(|at| at.center())
                }
            });
        }
        Ok(match target {
            Target::Device(name) if in_racks => {
                let device = device(name)?;
                let Some(rack) = device.rack_id.clone() else {
                    // It waits in the library for its place.
                    let id = format!("rack-waiting-{}", device.id.as_str());
                    self.look_around()?;
                    return Ok(self.cx.update(|cx| tour::found(&id, cx)).map(|at| at.center()));
                };
                let ru = device.ru.unwrap_or(1);
                // The middle of what is several units high.
                let high = device.ru_span.unwrap_or(1).max(1) - 1;
                racks.and_then(|racks| {
                    racks.read_with(&self.cx, |racks, _| {
                        let (a, b) = (
                            racks.unit_point(rack.as_str(), ru)?,
                            racks.unit_point(rack.as_str(), ru + high)?,
                        );
                        let middle = nexmap_model::Point { x: (a.x + b.x) / 2., y: (a.y + b.y) / 2. };
                        Some(racks.window_point(middle))
                    })
                })
            }
            Target::Device(name) => {
                let id = device(name)?.id.clone();
                self.cx.update(|cx| diagram.read(cx).canvas().read(cx).position_of(&id))
            }
            Target::Link(a, b) => {
                let (a, b) = (&device(a)?.id, &device(b)?.id);
                let link = document.links.iter().find(|l| l.touches(a) && l.touches(b));
                let id = link.ok_or("they are not linked")?.id.clone();
                self.cx.update(|cx| diagram.read(cx).canvas().read(cx).position_of(&id))
            }
            Target::Port(name, port) => {
                if let Some(parts) = parts {
                    return Ok(self.cx.update(|cx| parts.read(cx).point_of(port, cx)));
                }
                let device = device(name)?;
                let found = device.interfaces.iter().find(|p| p.name == *port);
                let found = found.ok_or_else(|| {
                    let names: Vec<_> = device.interfaces.iter().map(|p| p.name.as_str()).collect();
                    format!("{name} has no port {port}, only {}", names.join(", "))
                })?;
                let at = PortRef { device_id: device.id.clone(), iface_id: found.id.clone() };
                racks.and_then(|racks| {
                    racks.read_with(&self.cx, |racks, _| match racks.is_in_3d() {
                        true => racks.port_in_room(&at),
                        false => racks.port_point(&at).map(|p| racks.window_point(p)),
                    })
                })
            }
            Target::Unit(ru) => racks.and_then(|racks| {
                racks.read_with(&self.cx, |racks, _| {
                    let rack = racks.current_rack()?.clone();
                    racks.unit_point(rack.as_str(), *ru).map(|p| racks.window_point(p))
                })
            }),
            Target::Place(x, y) => {
                let at = nexmap_model::Point { x: *x, y: *y };
                Some(self.cx.update(|cx| diagram.read(cx).canvas().read(cx).window_position(at)))
            }
            _ => None,
        })
    }
}

/// The part of the window that has this in its middle, or as near as the window allows.
fn framed(x: f64, y: f64, closer: f64) -> (f64, f64, f64) {
    let closer = closer.max(1.);
    let (w, h) = (f64::from(WINDOW.0), f64::from(WINDOW.1));
    let (across, down) = (w / closer, h / closer);
    ((x - across / 2.).clamp(0., w - across), (y - down / 2.).clamp(0., h - down), closer)
}

fn middle((left, top, closer): (f64, f64, f64)) -> (f64, f64) {
    (left + f64::from(WINDOW.0) / closer / 2., top + f64::from(WINDOW.1) / closer / 2.)
}

/// A part of the window on the way from one to another. Its edges go evenly, so whatever is
/// looked at goes to its place on a straight line.
fn between(a: (f64, f64, f64), b: (f64, f64, f64), t: f64) -> (f64, f64, f64) {
    if t >= 1. {
        return b;
    }
    // Closer by the same share in every frame, or the end of it would seem to rush.
    let closer = a.2 * (b.2 / a.2).powf(t);
    let share =
        if (b.2 / a.2 - 1.).abs() < 1e-6 { t } else { (1. / a.2 - 1. / closer) / (1. / a.2 - 1. / b.2) };
    (a.0 + (b.0 - a.0) * share, a.1 + (b.1 - a.1) * share, closer)
}

/// What is written on the keys.
fn named(stroke: &Keystroke) -> String {
    let mods = stroke.modifiers;
    let mut names = Vec::new();
    for (on, name) in [(mods.control, "Ctrl"), (mods.alt, "Alt"), (mods.shift, "Shift")] {
        if on {
            names.push(name.to_owned());
        }
    }
    names.push(match stroke.key.as_str() {
        "escape" => "Esc".into(),
        key if key.chars().count() == 1 => key.to_uppercase(),
        key => {
            let mut letters = key.chars();
            letters.next().map(|c| c.to_uppercase().chain(letters).collect()).unwrap_or_default()
        }
    });
    names.join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_camera_never_leaves_the_window_and_arrives_where_it_should() {
        let corner = framed(0., 0., 2.);
        assert_eq!(corner, (0., 0., 2.));
        let (left, top, closer) = framed(1280., 648., 2.);
        assert_eq!((left + 640., top + 324., closer), (1280., 648., 2.));
        let all = (0., 0., 1.);
        for i in 0..=100 {
            let (left, top, closer) = between(all, (640., 324., 2.), ease(f64::from(i) / 100.));
            assert!(left + 1280. / closer <= 1280.001 && top + 648. / closer <= 648.001, "{i}");
        }
        assert_eq!(between(all, corner, 1.), corner);
    }

    #[test]
    fn keys_are_written_as_on_a_keyboard() {
        let name = |keys: &'static str| named(&Keystroke::parse(keys).expect("a key"));
        assert_eq!(name("ctrl-shift-l"), "Ctrl+Shift+L");
        assert_eq!((name("escape"), name("c")), ("Esc".into(), "C".into()));
    }
}
