//! The screen: the place on the left, and what happened beside it.

use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        menu::{DropdownMenu as _, PopupMenuItem},
        scroll::ScrollableElement as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::{
    Device::Light,
    Icon,
    Material::Print,
    Pt,
    solid::{project, round_rect},
};
use nexmap_ground::find::Target as Standing;
use nexmap_model::{Document, Id};

use nexmap_rack::solid::Room;
use nexmap_running::{
    guests,
    layout::{Block, blocks, key_of, set_out},
    net::{Kind, Net},
    page::{Edge, Shape, Tone as Hue, stroke, through},
    plan::{Design, Key, add_cord, plug},
    scene::{Cable, Scene},
    tale::{Mishap, Tale, advice, words},
};

use super::{
    super::{self as act, Face, faces},
    outline::{Loose, Outlines, PLAIN, Under},
    paint::{self, Eye, Kept, View},
};
use crate::running::{Turned, turned};
use crate::{
    assets::icon,
    audio::{self, Sound},
    editor::{Event, Session},
    home::pieces::{dot, icon_button, quiet},
    motion::{self, Mark, Motion},
    notes, settings,
    ui::{Tone, eyebrow},
};

/// What this view asks of the one round it.
#[derive(Clone, Debug, PartialEq)]
pub enum RoomsEvent {
    GoHome,
    Save,
    Export,
    /// To the plan, and to something in it.
    Plan(Option<Key>),
    /// The same design as a sheet.
    Sheet,
}

/// How large the drawing is, from the whole of it to a close look at a port.
const MOST: f32 = 14.;
const LEAST: f32 = 0.12;
/// From here on everything is drawn with all there is to it.
const CLOSE: f32 = 2.2;

pub struct Rooms {
    session: Entity<Session>,
    /// Something was changed while this was not shown.
    stale: bool,
    design: Rc<Design>,
    room: Rc<Room>,
    blocks: Vec<Block>,
    at: usize,
    /// As the design says, or as somebody tries it.
    net: Rc<Net>,
    /// Drawn for a look at the whole, and for a close one, which is made when it is needed.
    pub(super) scene: Rc<Scene>,
    fine: Option<Rc<Scene>>,
    outlines: RefCell<Option<Rc<Outlines>>>,
    tale: Rc<Tale>,
    since: Instant,
    opened: Instant,
    /// The time to show, for a picture.
    pub(super) frozen: Option<f32>,
    pub(super) pulse: Option<f32>,
    eye: Eye,
    fits: bool,
    /// When somebody last moved the drawing.
    moved: Option<Instant>,
    /// The middle of what to look at and how close, for a picture.
    pub(super) near: Option<(Pt, f32)>,
    kept: Rc<RefCell<Kept>>,
    close: Rc<RefCell<Kept>>,
    size: (f32, f32),
    origin: Point<Pixels>,
    hover: Option<Aim>,
    /// Where the pointer was last, on the drawing.
    pointer: (f32, f32),
    held: Option<(Point<Pixels>, (f32, f32), bool)>,
    heard: f32,
    /// A machine that was tried in another place, and what it was plugged into there.
    tried: Option<(usize, usize)>,
    save_note: Option<(Tone, SharedString)>,
    /// Only the drawing, for showing it to others.
    alone: bool,
    beat: Option<Task<()>>,
    focus: FocusHandle,
    face_mark: Mark,
    _events: Subscription,
}

/// What the pointer is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Aim {
    Node(usize),
    Lead(usize),
}

impl EventEmitter<RoomsEvent> for Rooms {}

impl Focusable for Rooms {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Rooms {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let events = cx.subscribe(&session, |this, _, event: &Event, cx| {
            if matches!(event, Event::Edited) {
                this.stale = true;
                cx.notify();
            }
        });
        let now = Instant::now();
        let net = Net::new(&Document::new(""));
        let mut this = Self {
            session,
            stale: true,
            design: Rc::default(),
            room: Rc::default(),
            blocks: Vec::new(),
            at: 0,
            tale: Rc::new(Tale::calm(&net)),
            scene: Rc::new(Scene::new(&Document::new(""), &net, &Room::default(), Default::default(), false)),
            net: Rc::new(net),
            fine: None,
            outlines: RefCell::default(),
            since: now,
            opened: now,
            frozen: None,
            pulse: None,
            eye: Eye { scale: 1., at: (0., 0.) },
            fits: true,
            moved: None,
            near: None,
            kept: Rc::default(),
            close: Rc::default(),
            size: (0., 0.),
            origin: Point::default(),
            hover: None,
            pointer: (f32::MAX, f32::MAX),
            held: None,
            heard: 0.,
            tried: None,
            save_note: None,
            alone: false,
            beat: None,
            focus: cx.focus_handle().tab_stop(true),
            face_mark: Mark::new("rooms-face-mark"),
            _events: events,
        };
        this.refresh(cx);
        this
    }

    /// The rooms by themselves, to show them to other people.
    pub fn to_show(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        Self { alone: true, ..Self::new(session, cx) }
    }

    /// What the looks are called, of a few rooms each.
    pub fn names(&self) -> Vec<SharedString> {
        let full = self.blocks.iter().filter(|b| !b.is_empty());
        full.map(|b| b.name.clone().into()).collect()
    }

    /// Which of them is shown.
    pub fn at(&self) -> usize {
        self.at
    }

    /// Goes closer, or moves, as on the diagram.
    pub fn scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        match turned(event, cx) {
            Turned::Closer(by) => self.zoom(by, Some(self.local(event.position)), cx),
            Turned::Along(dx, dy) => {
                self.eye.at = (self.eye.at.0 + dx, self.eye.at.1 + dy);
                (self.fits, self.near) = (false, None);
                self.moved = Some(Instant::now());
                cx.notify();
            }
        }
    }

    /// Reads the design again if it has changed. What was happening has not, then: with
    /// another design it would end otherwise.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.stale) {
            return;
        }
        let session = self.session.read(cx);
        let document = session.document().clone();
        if self.design.document.as_ref() == Some(&document) {
            return;
        }
        let design = Design::new(&document);
        self.net = Rc::new((*design.net).clone());
        self.room = Rc::new(Room::new(&document, None));
        self.blocks = blocks(&design);
        self.design = Rc::new(design);
        self.at = self.at.min(self.blocks.len().saturating_sub(1));
        self.build();
    }

    fn build(&mut self) {
        let empty = Document::new("");
        let document = self.design.document.as_ref().unwrap_or(&empty);
        let setting =
            self.blocks.get(self.at).map(|b| set_out(&self.design, b, &self.room)).unwrap_or_default();
        self.scene = Rc::new(Scene::new(document, &self.net, &self.room, setting, false));
        self.tale = Rc::new(Tale::calm(&self.net));
        (self.fine, self.hover, self.tried) = (None, None, None);
        self.kept.borrow_mut().clear();
        self.close.borrow_mut().clear();
    }

    /// Shows other rooms of the design.
    pub fn go(&mut self, at: usize, cx: &mut Context<Self>) {
        if at < self.blocks.len() && self.at != at {
            self.at = at;
            self.fits = true;
            self.build();
            cx.notify();
        }
    }

    /// Shows the rooms that something is in, if it is anywhere.
    pub fn show(&mut self, keys: &[Key], cx: &mut Context<Self>) {
        self.refresh(cx);
        let design = self.design.clone();
        let mut things = keys.iter().filter_map(|k| design.at(k)).map(|i| design.machine(i));
        let at = things.find_map(|i| self.blocks.iter().position(|b| b.holds(&design, i)));
        if let Some(at) = at {
            self.go(at, cx);
        }
    }

    /// The machine that is pointed at, or else the room, as something that stands on a floor.
    pub fn stands(&self) -> Option<Standing> {
        if let Some(Aim::Node(node)) = self.hover
            && let Some(device) = self.net.nodes.get(node).and_then(|n| n.device.clone())
        {
            return Some(Standing::Thing(nexmap_model::SpotThing::device(device)));
        }
        let (block, document) = (self.blocks.get(self.at)?, self.design.document.as_ref()?);
        let all = (0..self.design.things.len()).filter(|i| block.holds(&self.design, *i));
        let own = all.filter_map(|i| document.devices.get(self.design.things[i].key.device()?.as_str()));
        let rooms: Vec<Id> = own.filter_map(|d| self.design.stands_in(&d.id).cloned()).collect();
        // One that is drawn, if any is.
        let drawn = |id: &&Id| document.room_outlines.iter().any(|o| o.location_id.as_ref() == Some(id));
        let room = rooms.iter().find(drawn).or_else(|| rooms.first())?;
        Some(Standing::Room(room.clone()))
    }

    pub fn set_save_note(&mut self, note: Option<(Tone, SharedString)>, cx: &mut Context<Self>) {
        self.save_note = note;
        cx.notify();
    }

    /// The node of that name, for pictures.
    #[cfg(feature = "frames")]
    pub(super) fn node(&self, name: &str) -> Option<usize> {
        self.net.named(name)
    }

    #[cfg(feature = "frames")]
    pub(super) fn point(&mut self, name: &str) {
        self.hover = self.node(name).map(Aim::Node);
    }

    /// How many looks of a few rooms there are. Used by tests.
    pub fn looks(&self) -> usize {
        self.blocks.len()
    }

    /// Whether everything works. Used by tests.
    pub fn is_calm(&self) -> bool {
        self.tale.mishap.is_none()
    }

    fn clock(&self) -> f32 {
        self.frozen.unwrap_or_else(|| self.since.elapsed().as_secs_f32())
    }

    fn say(&self, sound: Sound, cx: &App) {
        if settings::with(cx, |s| s.room_sounds) {
            audio::play(sound, cx);
        }
    }

    pub(super) fn happen(&mut self, mishap: Mishap, cx: &mut Context<Self>) {
        let clock = self.clock();
        notes::asked(cx);
        self.untry();
        self.tale = Rc::new(Tale::happen(&self.net, mishap, clock, &self.tale));
        self.start();
        self.say(
            match mishap {
                Mishap::Cat(_) => Sound::Purr,
                Mishap::Digger => Sound::Dig,
                Mishap::Outage | Mishap::Storm => Sound::Fail,
                Mishap::Cleaner(_) | Mishap::Pulled(_) | Mishap::Coffee(_) => Sound::Disconnect,
            },
            cx,
        );
        cx.notify();
    }

    fn start(&mut self) {
        self.since = Instant::now();
        self.heard = 0.;
    }

    fn untry(&mut self) {
        if self.tried.take().is_some() {
            self.net = Rc::new((*self.design.net).clone());
        }
    }

    pub(super) fn mend(&mut self, cx: &mut Context<Self>) {
        if self.tale.mishap.is_none() {
            return;
        }
        let clock = self.clock();
        self.tale = Rc::new(self.tale.mend(&self.net, clock));
        self.untry();
        self.start();
        self.say(Sound::Connect, cx);
        cx.notify();
    }

    /// Runs the same mishap with a machine plugged in elsewhere.
    fn attempt(&mut self, device: usize, to: usize, cx: &mut Context<Self>) {
        let Some(mishap) = self.tale.mishap else { return };
        self.net = Rc::new(self.net.moved(device, to));
        self.tried = Some((device, to));
        // With all that is pulled out, however many cables that are.
        let mut calm = Tale::calm(&self.net);
        (calm.mishap, calm.upset.pulled) = (self.tale.mishap, self.tale.upset.pulled.clone());
        self.tale = Rc::new(Tale::happen(&self.net, mishap, 0., &calm));
        self.start();
        self.say(Sound::Connect, cx);
        cx.notify();
    }

    /// Writes down in the design what was tried here, as one step to undo.
    fn keep(&mut self, cx: &mut Context<Self>) {
        let Some((device, to)) = self.tried else { return };
        let of = |node: usize| self.net.nodes.get(node).and_then(|n| n.device.clone());
        let (Some(device), Some(to)) = (of(device), of(to)) else { return };
        self.session.update(cx, |session, cx| {
            session.edit("Plug it in elsewhere", cx, |d| {
                // One with several cords and none in the wall gets another. A circle is refused, and
                // was never offered.
                if plug(d, &device, Some(&to)).is_err() {
                    let _ = add_cord(d, &device, Some(&to));
                }
            });
        });
        self.say(Sound::Connect, cx);
    }

    /// What can happen to this design: only what makes sense for it.
    pub(super) fn chances(&self) -> Vec<(Mishap, &'static str)> {
        let setting = &self.scene.setting;
        if setting.rooms.is_empty() {
            return Vec::new();
        }
        let mut all = Vec::new();
        if let Some((strip, ..)) = setting.strip {
            all.push(match setting.cleaner {
                Some(_) => (Mishap::Cleaner(strip), "The cleaner needs a socket"),
                None => (Mishap::Cat(strip), "The cat finds the power strip"),
            });
        }
        if setting.line.is_some() {
            all.push((Mishap::Digger, "A digger meets the fibre"));
        }
        all.push((Mishap::Outage, "The power goes out"));
        all.extend(self.plain_lead().map(|lead| (Mishap::Pulled(lead), "Somebody pulls a cable")));
        all.extend(setting.coffee.map(|c| (Mishap::Coffee(c.0), "A mug of coffee falls over")));
        if setting.line.is_some() {
            all.push((Mishap::Storm, "Lightning strikes"));
        }
        all
    }

    /// The lead to pull for the choice of that name: one in plain sight, that would be missed
    /// the most.
    pub(super) fn plain_lead(&self) -> Option<usize> {
        let ways = self.scene.runs.iter().filter(|w| w.look != Cable::Power);
        let cost = |lead: usize| {
            let upset = nexmap_running::net::Upset { pulled: [lead].into(), ..Default::default() };
            self.net.solve(&upset).up.iter().filter(|up| !**up).count()
        };
        ways.map(|w| w.lead).max_by_key(|lead| (cost(*lead), usize::MAX - lead))
    }

    /// Sounds for what has changed since the last time, and a battery that has run out.
    fn listen(&mut self, cx: &mut Context<Self>) {
        let clock = self.clock();
        let mut next = None;
        for node in 0..self.net.nodes.len() {
            if let Some((at, on)) = self.tale.turn(node)
                && at > self.heard
                && at <= clock
                && !matches!(self.net.nodes[node].kind, Kind::Person(_))
            {
                next = Some(if on { Sound::Recover } else { Sound::Fail });
            }
        }
        if next.is_none()
            // Of one of which nobody knows the time, no minute can be told.
            && self.tale.batteries.iter().filter(|b| b.1.is_finite()).any(|b| {
                // Every fifth minute, and each of the last three.
                let left = |t: f32| self.tale.left(b.0, t).map_or(0, |m| m.ceil() as u32);
                let (before, now) = (left(self.heard), left(clock));
                before != now && (now % 5 == 0 || now <= 3)
            })
        {
            next = Some(Sound::LowBattery);
        }
        self.heard = clock;
        if let Some(sound) = next {
            self.say(sound, cx);
        }
        if self.frozen.is_none()
            && let Some(tale) = self.tale.runs_out(&self.net, clock)
        {
            self.tale = Rc::new(tale);
            self.start();
            cx.notify();
        }
    }

    /// Whether somebody is moving the drawing. It is drawn in full as soon as they stop.
    fn is_moving(&self) -> bool {
        self.moved.is_some_and(|at| at.elapsed() < Duration::from_millis(90))
    }

    /// Keeps time while something moves: every frame while things go out or come back, and
    /// calmly otherwise. Nothing at all when the system asks for less motion.
    fn keep_time(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.frozen.is_some() {
            return;
        }
        let still = !Motion::of(cx).moves();
        if still && self.clock() < self.tale.end() {
            // It has happened, and nothing of it is seen on its way.
            self.since = Instant::now() - Duration::from_secs_f32(self.tale.end() + 0.2);
        }
        self.listen(cx);
        if self.is_moving() {
            motion::once_more(window);
            return;
        }
        let clock = self.clock();
        let busy = clock < self.tale.end() + 0.1;
        if busy {
            motion::go_on(window);
            self.beat = None;
            return;
        }
        let live = !self.tale.batteries.is_empty();
        if still && !live {
            self.beat = None;
            return;
        }
        if self.beat.is_none() && window.is_window_active() {
            // A breath and a light need no more than this.
            let wait = Duration::from_millis(if still { 450 } else { 40 });
            self.beat = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |this, cx| {
                    this.beat = None;
                    cx.notify();
                });
            }));
        }
    }

    // ---- looking about ----------------------------------------------------

    fn fitted(&self) -> Eye {
        let (w, h) = self.size;
        if self.scene.setting.rooms.is_empty() {
            return Eye { scale: 1., at: (w / 2., h / 2.) };
        }
        if let Some((mid, scale)) = self.near {
            return Eye { scale, at: (w / 2. - mid[0] * scale, h / 2. - mid[1] * scale) };
        }
        let b = self.scene.bounds;
        let (gap, top) = (28., 26.);
        let scale = ((w - gap * 2.) / (b[2] - b[0])).min((h - top * 2.) / (b[3] - b[1])).clamp(LEAST, MOST);
        let mid = [(b[0] + b[2]) / 2., (b[1] + b[3]) / 2.];
        Eye { scale, at: (w / 2. - mid[0] * scale, h / 2. - mid[1] * scale) }
    }

    fn zoom(&mut self, factor: f32, at: Option<(f32, f32)>, cx: &mut Context<Self>) {
        let at = at.unwrap_or((self.size.0 / 2., self.size.1 / 2.));
        let on = self.eye.back(at);
        let scale = (self.eye.scale * factor).clamp(LEAST, MOST);
        self.eye = Eye { scale, at: (at.0 - on[0] * scale, at.1 - on[1] * scale) };
        self.fits = false;
        self.near = None;
        self.moved = Some(Instant::now());
        cx.notify();
    }

    /// Slides and enlarges a little, for timing.
    #[cfg(feature = "frames")]
    pub fn look_about(&mut self, frame: usize, cx: &mut Context<Self>) {
        let turn = frame as f32 * 0.05;
        self.zoom(1. + turn.sin() * 0.01, Some((500. + turn.cos() * 200., 400.)), cx);
    }

    fn local(&self, at: Point<Pixels>) -> (f32, f32) {
        let p = at - self.origin;
        (p.x.into(), p.y.into())
    }

    /// The drawing that is shown at this size. Close up things have a little more to them.
    fn seen(&self) -> &Rc<Scene> {
        self.fine.as_ref().filter(|_| self.eye.scale > CLOSE).unwrap_or(&self.scene)
    }

    /// The outlines of that, which are kept until another is shown.
    fn outlines(&self) -> Rc<Outlines> {
        let (scene, plain) = (self.seen(), self.eye.scale < PLAIN);
        let mut known = self.outlines.borrow_mut();
        match known.as_ref().filter(|o| Rc::ptr_eq(&o.scene, scene) && o.plain == plain) {
            Some(outlines) => outlines.clone(),
            None => known.insert(Rc::new(Outlines::new(scene, plain))).clone(),
        }
    }

    /// The cables that were pulled, as they hang in the end.
    fn loose(&self) -> Vec<Loose> {
        let out = |lead: &usize| {
            let run = self.seen().runs.iter().position(|w| w.lead == *lead)?;
            Some(Loose { lead: *lead, shapes: self.seen().hanging(run, 1., 0.).shapes })
        };
        self.tale.upset.pulled.iter().filter_map(out).collect()
    }

    /// What is drawn under the pointer.
    fn under(&self, at: Point<Pixels>) -> Option<Under> {
        let p = self.eye.back(self.local(at));
        self.outlines().meant(p, self.eye.scale, 7. / self.eye.scale, &self.loose())
    }

    /// What a press there would unplug, or plug in again. That is framed before.
    fn aim(&self, at: Point<Pixels>) -> Option<Aim> {
        match self.under(at)? {
            Under::Node(node) => self.lead_of(node).map(|_| Aim::Node(node)),
            Under::Lead(lead) => Some(Aim::Lead(lead)),
            Under::Other => None,
        }
    }

    fn point_at(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.pointer = self.local(at);
        let aim = self.aim(at);
        if aim != self.hover {
            self.hover = aim;
            cx.notify();
        }
    }

    /// A line along both sides of a cable, wherever it is now.
    fn round_lead(&self, lead: usize) -> Vec<Vec<Pt>> {
        let wide = |own: f32| own + 6. / self.eye.scale;
        if let Some(loose) = self.loose().into_iter().find(|l| l.lead == lead) {
            return loose.shapes.into_iter().map(|s| s.points).collect();
        }
        let own = self.seen().runs.iter().filter(|w| w.lead == lead);
        own.map(|w| {
            let line: Vec<Pt> = w.points.iter().map(|p| project(*p)).collect();
            stroke(&through(&line), |_| wide(2.))
        })
        .collect()
    }

    /// The cords of a machine.
    fn leads_of(&self, node: usize) -> Vec<usize> {
        let leads = self.net.leads.iter().enumerate();
        leads.filter(|(_, l)| l.power && l.to == node && l.cable).map(|(i, _)| i).collect()
    }

    /// The first cord of a machine.
    fn lead_of(&self, node: usize) -> Option<usize> {
        self.leads_of(node).first().copied()
    }

    /// Which cord a press on a machine pulls, by its place among them all: the first that is still
    /// in. `None` when all of them are out, and the press puts them back.
    fn turn(&self, node: usize) -> (Option<usize>, Vec<usize>) {
        let leads = self.leads_of(node);
        (leads.iter().position(|l| !self.tale.upset.pulled.contains(l)), leads)
    }

    /// The next thing that can be unplugged, for the keyboard.
    fn step(&mut self, back: bool, cx: &mut Context<Self>) {
        let mut all: Vec<(usize, f32)> = self
            .scene
            .spots
            .iter()
            .filter(|(n, _)| self.lead_of(*n).is_some())
            .map(|(n, b)| (*n, b[0]))
            .collect();
        all.sort_by(|a, b| a.1.total_cmp(&b.1));
        let here = all.iter().position(|(n, _)| self.hover == Some(Aim::Node(*n)));
        let next = match (here, back) {
            (Some(i), false) => (i + 1) % all.len(),
            (Some(i), true) => (i + all.len() - 1) % all.len(),
            (None, false) => 0,
            (None, true) => all.len().saturating_sub(1),
        };
        if let Some((node, _)) = all.get(next) {
            self.hover = Some(Aim::Node(*node));
            cx.notify();
        }
    }

    /// Goes to the plan, to what the pointer is on.
    fn show_in_plan(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(Under::Node(node)) = self.under(at) else { return };
        if let Some(key) = key_of(&self.design, node) {
            cx.emit(RoomsEvent::Plan(Some(key)));
        }
    }

    /// Pulls what is framed, and nothing that has only just come under the pointer.
    fn press(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let framed = self.hover;
        self.point_at(at, cx);
        if framed == self.hover {
            self.pull(framed, cx);
        }
    }

    fn pull(&mut self, aim: Option<Aim>, cx: &mut Context<Self>) {
        let back = match aim {
            Some(Aim::Lead(lead)) if self.tale.upset.pulled.contains(&lead) => vec![lead],
            Some(Aim::Lead(lead)) => return self.happen(Mishap::Pulled(lead), cx),
            Some(Aim::Node(node)) => match self.turn(node) {
                (Some(next), leads) => return self.happen(Mishap::Pulled(leads[next]), cx),
                (None, leads) => leads,
            },
            None => return,
        };
        if back.is_empty() {
            return;
        }
        // Others that were pulled stay out.
        let Some(tale) = self.tale.plug_in(&self.net, &back, self.clock()) else { return self.mend(cx) };
        self.tale = Rc::new(tale);
        self.start();
        self.say(Sound::Connect, cx);
        cx.notify();
    }

    // ---- drawing ------------------------------------------------------------

    fn stage(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity();
        let clock = self.clock();
        let pulse = self.pulse.unwrap_or_else(|| self.opened.elapsed().as_secs_f32());
        let still = !Motion::of(cx).moves() && self.pulse.is_none();
        let hint = match self.hover {
            Some(Aim::Node(node)) => self.net.nodes.get(node).map(|n| match self.turn(node) {
                (Some(next), leads) if leads.len() > 1 => {
                    format!("Unplug {} (cord {} of {})", n.name, next + 1, leads.len())
                }
                (Some(_), _) => format!("Unplug {}", n.name),
                (None, _) => format!("Plug in {}", n.name),
            }),
            Some(Aim::Lead(lead)) => self.net.leads.get(lead).map(|l| {
                let name = |i: usize| self.net.nodes.get(i).map_or("", |n| n.name.as_str());
                let out = self.tale.upset.pulled.contains(&lead);
                format!("{} {} to {}", if out { "Plug in" } else { "Pull out" }, name(l.from), name(l.to))
            }),
            None => None,
        };
        div()
            .id("running-stage")
            .debug_selector(|| "rooms-stage".into())
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .role(Role::Group)
            .aria_label("The place, with everything in it and what it hangs on")
            .when(self.hover.is_some(), |el| el.cursor(CursorStyle::PointingHand))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.point_at(event.position, cx);
                    this.held = Some((event.position, this.eye.at, false));
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if let Some((from, at, moved)) = &mut this.held {
                    let by = event.position - *from;
                    let (dx, dy): (f32, f32) = (by.x.into(), by.y.into());
                    if *moved || dx.hypot(dy) > 4. {
                        *moved = true;
                        this.eye.at = (at.0 + dx, at.1 + dy);
                        this.fits = false;
                        this.near = None;
                        this.moved = Some(Instant::now());
                        cx.notify();
                    }
                    return;
                }
                this.point_at(event.position, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, _, cx| {
                    if let Some((_, _, false)) = this.held.take() {
                        this.press(event.position, cx);
                    }
                }),
            )
            // Let go of over a button, or outside.
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, _| this.held = None))
            .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !over && this.hover.take().is_some() {
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, _, cx| this.show_in_plan(event.position, cx)),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                this.scroll(event, cx);
                this.point_at(event.position, cx);
            }))
            .child(
                canvas(
                    {
                        let this = this.clone();
                        move |bounds, _, cx| {
                            let again = this.clone();
                            this.update(cx, |this, cx| {
                                this.origin = bounds.origin;
                                this.size = (bounds.size.width.into(), bounds.size.height.into());
                                if this.fits {
                                    let before = this.eye.scale;
                                    this.eye = this.fitted();
                                    // How close it is stands in the corner, and that is drawn already.
                                    if before != this.eye.scale {
                                        cx.defer(move |cx| again.update(cx, |_, cx| cx.notify()));
                                    }
                                }
                                if this.eye.scale > CLOSE
                                    && this.fine.is_none()
                                    && let Some(document) = &this.design.document
                                {
                                    let setting = this.scene.setting.clone();
                                    this.fine = Some(Rc::new(Scene::new(
                                        document, &this.net, &this.room, setting, true,
                                    )));
                                }
                            });
                        }
                    },
                    move |bounds, (), window, cx| {
                        let (scene, net, tale, eye, moves, kept, (hover, frame)) =
                            this.read_with(cx, |this, _| {
                                let scene = this.seen().clone();
                                let kept = if !Rc::ptr_eq(&scene, &this.scene) {
                                    this.close.clone()
                                } else {
                                    this.kept.clone()
                                };
                                let (hover, frame) = match this.hover {
                                    Some(Aim::Node(node)) => {
                                        (Some(node), this.outlines().round(node, 4. / this.eye.scale))
                                    }
                                    Some(Aim::Lead(lead)) => (None, this.round_lead(lead)),
                                    None => (None, Vec::new()),
                                };
                                (
                                    scene,
                                    this.net.clone(),
                                    this.tale.clone(),
                                    this.eye,
                                    this.is_moving(),
                                    kept,
                                    (hover, frame),
                                )
                            });
                        let view = View {
                            scene: &scene,
                            net: &net,
                            tale: &tale,
                            clock,
                            pulse,
                            still,
                            eye,
                            moves,
                            hover,
                            frame: &frame,
                        };
                        paint::paint(&view, &mut kept.borrow_mut(), bounds, window, cx);
                    },
                )
                .size_full(),
            )
            .children(hint.map(|text| {
                // It goes out of the way of the pointer, so that it never hides what is pressed.
                let near = self.pointer.0 < 480. && self.pointer.1 < 64.;
                div()
                    .debug_selector(|| "rooms-hint".into())
                    .absolute()
                    .map(|el| if near { el.bottom_4() } else { el.top_4() })
                    .left_4()
                    .px_2p5()
                    .py_1()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().popover)
                    .text_xs()
                    .child(text)
            }))
            .when(!self.alone, |el| {
                el.child(
                    div()
                        .debug_selector(|| "rooms-corner".into())
                        .occlude()
                        .absolute()
                        .right_4()
                        .bottom_4()
                        .flex()
                        .items_center()
                        .p(px(3.))
                        .gap_0p5()
                        .rounded(cx.theme().radius)
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().background)
                        .child(
                            icon_button("running-out", Icon::ZoomOut, "Smaller")
                                .on_click(cx.listener(|this, _, _, cx| this.zoom(1. / 1.25, None, cx))),
                        )
                        .child(
                            div()
                                .w(px(42.))
                                .flex()
                                .justify_center()
                                .child(crate::ui::figures(format!("{:.0}%", self.eye.scale * 100.))),
                        )
                        .child(
                            icon_button("running-in", Icon::ZoomIn, "Larger")
                                .on_click(cx.listener(|this, _, _, cx| this.zoom(1.25, None, cx))),
                        )
                        .child(icon_button("running-fit", Icon::Fit, "Show all of it").on_click(
                            cx.listener(|this, _, _, cx| {
                                (this.fits, this.near) = (true, None);
                                cx.notify();
                            }),
                        )),
                )
            })
    }

    fn header(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let title = crate::editor::project_name(&self.session, window, cx);
        let border = cx.theme().border;
        let tight = f32::from(window.viewport_size().width) < 900.;
        let line = || div().w(px(1.)).h(px(20.)).mx_1().flex_none().bg(border);
        let session = self.session.read(cx);
        let stands = crate::between::has_floors(session.document(), cx) && self.stands().is_some();
        let letters = session.document().project.name.chars().count() as f32;
        let unsaved = session.has_unsaved_changes();
        let (undo, redo) = (session.editor().undo_label().is_some(), session.editor().redo_label().is_some());
        let (tone, saved) = self.save_note.clone().unwrap_or(if unsaved {
            (Tone::Warning, "Not saved yet".into())
        } else {
            (Tone::Good, "Saved".into())
        });
        let (all, own) = settings::with(cx, |s| (s.sound, s.room_sounds));
        let on = all && own;
        let names: Vec<SharedString> = self.blocks.iter().map(|b| b.name.clone().into()).collect();
        let this = cx.entity();
        let here = self.at;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(px(48.))
            .px_3()
            .border_b_1()
            .border_color(border)
            .child(
                icon_button("rooms-back", Icon::ArrowLeft, "Back to home")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(RoomsEvent::GoHome))),
            )
            .child(
                div()
                    .w(px((letters * 7.6 + 20.).clamp(76., if tight { 112. } else { 240. })))
                    .min_w(px(36.))
                    .flex_shrink(1.)
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                div()
                    .id("rooms-saved")
                    .w(px(8.))
                    .flex_none()
                    .tooltip(crate::home::pieces::tip(saved))
                    .when(tone != Tone::Good, |el| el.child(dot(tone.colour(cx), 6.))),
            )
            .child(line())
            .child(
                div()
                    .relative()
                    .flex_none()
                    .child({
                        let this = cx.entity().downgrade();
                        faces(Face::Rooms, tight, &self.face_mark, cx, move |face, _, cx| {
                            let _ = this.update(cx, |_, cx| {
                                cx.emit(match face {
                                    Face::Sheet => RoomsEvent::Sheet,
                                    _ => RoomsEvent::Plan(None),
                                });
                            });
                        })
                    })
                    .child(crate::tour::mark("running-faces")),
            )
            .when(names.len() > 1, |el| {
                let shown = names.get(here).cloned().unwrap_or_default();
                el.child(line()).child(
                    Button::new("rooms-which")
                        .debug_selector(|| "rooms-which".into())
                        .outline()
                        .small()
                        .label(shown)
                        .dropdown_caret(true)
                        .accessibility_label("Which rooms")
                        .dropdown_menu(move |menu, _, _| {
                            names.iter().enumerate().fold(
                                menu.max_h(px(420.)).scrollable(true),
                                |menu, (i, name)| {
                                    let this = this.clone();
                                    menu.item(
                                        PopupMenuItem::new(name.clone()).checked(i == here).on_click(
                                            move |_, _, cx| this.update(cx, |this, cx| this.go(i, cx)),
                                        ),
                                    )
                                },
                            )
                        }),
                )
            })
            .child(div().flex_1())
            .when(stands, |el| {
                el.child(
                    icon_button("rooms-floor", Icon::Location, crate::between::show_words())
                        .debug_selector(|| "rooms-floor".into())
                        .on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(crate::keys::ShowOnFloor), cx);
                        }),
                )
            })
            .when(!tight, |el| {
                el.child(icon_button("rooms-undo", Icon::Undo, "Undo").disabled(!undo).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.session.update(cx, |s, cx| s.undo(cx));
                    },
                )))
                .child(
                    icon_button("rooms-redo", Icon::Redo, "Redo").disabled(!redo).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.session.update(cx, |s, cx| s.redo(cx));
                        },
                    )),
                )
            })
            .child({
                let (glyph, label) = if on {
                    (Icon::Sound, "Sounds in the rooms are on")
                } else {
                    (Icon::Mute, if all { "Sounds in the rooms are off" } else { "All sounds are off" })
                };
                icon_button("rooms-sound", glyph, label).on_click(cx.listener(|_, _, _, cx| {
                    settings::change(cx, |s| {
                        // Where all sounds are off, turning these on needs those on too.
                        s.room_sounds = !(s.sound && s.room_sounds);
                        s.sound |= s.room_sounds;
                    });
                    audio::play(Sound::Toggle, cx);
                    cx.notify();
                }))
            })
            .child(
                Button::new("rooms-export")
                    .outline()
                    .small()
                    .icon(icon(Icon::Export))
                    .accessibility_label("Export")
                    .when(!tight, |b| b.label("Export"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(RoomsEvent::Export))),
            )
            .child(
                Button::new("rooms-save")
                    .primary()
                    .small()
                    .label("Save")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(RoomsEvent::Save))),
            )
    }

    /// What to do where there is nothing to show.
    fn nothing(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div().size_full().absolute().flex().items_center().justify_center().child(
            div()
                .occlude()
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .max_w(px(360.))
                .text_center()
                .child(
                    div()
                        .text_size(px(17.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("There is nothing to furnish yet."),
                )
                .child(quiet("Add a machine in the plan, and it stands in a room here.", cx).text_sm())
                .child(
                    Button::new("rooms-to-plan")
                        .primary()
                        .label("Go to the plan")
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(RoomsEvent::Plan(None)))),
                ),
        )
    }

    fn side(&mut self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (clock, net) = (self.clock(), self.net.clone());
        let theme = cx.theme();
        let (border, muted) = (theme.border, theme.muted_foreground);
        let said = words(&net, &self.tale, clock);
        let calm = self.tale.mishap.is_none();
        let scale = settings::with(cx, |s| s.text.scale());
        // The pictures of the choices would leave no room for what would help.
        let short = f32::from(window.viewport_size().height) / scale < 860.;
        // In the least of windows all of it scrolls together.
        let tiny = f32::from(window.viewport_size().height) / scale < 560.;
        let below = |cx: &mut Context<Self>| {
            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(eyebrow("Let life happen", cx))
                .child(self.plain_choices(cx))
        };
        let below = tiny.then(|| below(cx));
        let settled = self.frozen.is_none() || clock >= self.tale.end() - 0.5;
        let advice = advice(&net, &self.tale).filter(|_| self.tried.is_none() && settled);
        let because = |node: usize| self.tale.state.because.get(node).copied().flatten();
        let lost = |node: usize| {
            self.design.document.as_ref().map_or_else(String::new, |d| net.lost(d, because(node)))
        };
        let people = net.nodes.iter().enumerate().filter_map(|(i, node)| {
            let Kind::Person(who) = node.kind else { return None };
            let who = net.people.get(who)?;
            let on = self.tale.goes_on(i, clock);
            // Nobody knows whether those notice of whom nothing says what they use.
            let own = self.design.at(&Key::Person(who.id.clone()));
            if on && !own.is_some_and(|own| self.design.says_use(own)) {
                return None;
            }
            let is_cut = self.tale.cut_people.contains(&i);
            Some(
                div()
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .text_sm()
                    .child(dot(if on { Tone::Good.colour(cx) } else { Tone::Bad.colour(cx) }, 7.))
                    .child(div().flex_1().min_w_0().child(div().when(on, |el| el.text_color(muted)).child(
                        format!(
                            "{}{}.",
                            who.name,
                            if on {
                                who.content.clone()
                            } else if is_cut {
                                if self.tale.cut.is_empty() {
                                    " has no internet".into()
                                } else {
                                    " cannot reach the rest".into()
                                }
                            } else {
                                lost(i)
                            }
                        ),
                    ))),
            )
        });
        let people: Vec<_> = people.collect();
        let unsaid = self.design.unsaid_users();
        let section = || div().flex().flex_col().gap_3().p_4().border_b_1().border_color(border);
        div()
            .w(px(if f32::from(window.viewport_size().width) < 1000. { 250. } else { 340. }))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .border_l_1()
            .border_color(border)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .child(
                        section().child(eyebrow("What stops if…", cx)).child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_2()
                                // Room for the longest, so that nothing below jumps.
                                .min_h(px(if short { 60. } else { 118. }))
                                .child(
                                    div()
                                        .text_size(px(20.))
                                        .line_height(px(26.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(said.what),
                                )
                                .child(quiet(said.then, cx).text_sm().line_height(px(20.)))
                                .children(
                                    self.design.planned_words().map(|words| quiet(words, cx).text_sm()),
                                ),
                        ),
                    )
                    .children(below.map(|below| section().child(below)))
                    .when(!people.is_empty() || unsaid.is_some(), |el| {
                        el.child(
                            section()
                                .child(eyebrow("Who notices", cx))
                                .when(!people.is_empty(), |el| {
                                    el.child(div().flex().flex_col().gap_2().children(people))
                                })
                                .children(unsaid.map(|words| quiet(words, cx).text_sm())),
                        )
                    })
                    .when(self.tried.is_some(), |el| {
                        el.child(
                            section()
                                .border_b_0()
                                .child(eyebrow("Tried", cx))
                                .child(
                                    quiet("This is only tried. The design still says otherwise.", cx)
                                        .text_sm(),
                                )
                                .child(
                                    div().flex().child(
                                        Button::new("rooms-keep")
                                            .debug_selector(|| "rooms-keep".into())
                                            .outline()
                                            .small()
                                            .label("Keep it in the design")
                                            .on_click(cx.listener(|this, _, _, cx| this.keep(cx))),
                                    ),
                                ),
                        )
                    })
                    .children(advice.map(|advice| {
                        let (device, to) = (advice.device, advice.to);
                        section().border_b_0().child(eyebrow("What would help", cx)).child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_3()
                                .child(div().text_sm().line_height(px(20.)).child(advice.text))
                                .child(
                                    div().flex().child(
                                        Button::new("running-try")
                                            .debug_selector(|| "running-try".into())
                                            .outline()
                                            .small()
                                            .label(advice.action)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.attempt(device, to, cx)
                                            })),
                                    ),
                                ),
                        )
                    })),
            )
            // Below what scrolls, so that it stays where it is while the words above it change.
            .child(
                div().flex_none().p_4().child(
                    Button::new("running-mend")
                        .primary()
                        .w_full()
                        .icon(icon(Icon::Power))
                        .label("Put everything back")
                        .disabled(calm)
                        .on_click(cx.listener(|this, _, _, cx| this.mend(cx))),
                ),
            )
            .when(!tiny, |el| {
                el.child(
                    div()
                        .debug_selector(|| "rooms-life".into())
                        .flex_none()
                        .p_4()
                        .border_t_1()
                        .border_color(border)
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(eyebrow("Let life happen", cx))
                        .child(if short {
                            self.plain_choices(cx).into_any_element()
                        } else {
                            self.choices(cx).into_any_element()
                        }),
                )
            })
    }

    /// The mishaps as words only, for a window that is not high.
    fn plain_choices(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows = self.chances().into_iter().enumerate().map(|(i, (mishap, label))| {
            let on = self.tale.mishap == Some(mishap);
            Button::new(("rooms-choice", i))
                .outline()
                .xsmall()
                .label(label)
                .toggled(on)
                .when(on, |b| b.primary())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.tale.mishap == Some(mishap) { this.mend(cx) } else { this.happen(mishap, cx) }
                }))
        });
        div().flex().flex_wrap().gap_1p5().children(rows.collect::<Vec<_>>())
    }

    /// The mishaps, each with its own small picture.
    fn choices(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let all = self.chances();
        let theme = cx.theme();
        let (border, fore, back, hover) =
            (theme.border, theme.foreground, theme.muted.opacity(0.5), theme.muted_foreground);
        let cards = all.into_iter().enumerate().map(|(i, (mishap, label))| {
            let on = self.tale.mishap == Some(mishap);
            div()
                .id(("running-choice", i))
                .debug_selector(move || format!("running-choice-{i}"))
                .role(Role::Button)
                .aria_label(label)
                .aria_toggled(if on { Toggled::True } else { Toggled::False })
                .tab_index(0)
                .w(px(98.))
                .flex()
                .flex_col()
                .rounded(px(6.))
                .overflow_hidden()
                .cursor_pointer()
                .border_1()
                .border_color(if on { fore } else { border })
                .hover(|el| el.border_color(hover))
                .focus_visible(|el| el.border_color(fore))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.tale.mishap == Some(mishap) { this.mend(cx) } else { this.happen(mishap, cx) }
                }))
                .child(
                    div().h(px(62.)).w_full().bg(back).child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, (), window, cx| {
                                let which = match mishap {
                                    Mishap::Cat(_) => 0,
                                    Mishap::Cleaner(_) => 1,
                                    Mishap::Digger => 2,
                                    Mishap::Outage => 3,
                                    Mishap::Pulled(_) => 4,
                                    Mishap::Coffee(_) => 5,
                                    Mishap::Storm => 6,
                                };
                                paint::vignette(which, || vignette(mishap), bounds, window, cx);
                            },
                        )
                        .size_full(),
                    ),
                )
                .child(
                    div()
                        .px_2()
                        .py_1p5()
                        .min_h(px(46.))
                        .border_t_1()
                        .border_color(border)
                        .text_xs()
                        .line_height(px(15.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(label),
                )
        });
        div().flex().flex_wrap().gap(px(7.)).children(cards.collect::<Vec<_>>())
    }
}

/// The picture on a choice, drawn with the same models as the scene.
fn vignette(mishap: Mishap) -> Vec<Shape> {
    match mishap {
        Mishap::Cat(_) => guests::cat(0., 0.),
        Mishap::Cleaner(_) => guests::vacuum([0., 0., 0.]).shapes,
        Mishap::Digger => guests::digger([0., 0., 0.], 0.7).shapes,
        Mishap::Coffee(_) => guests::coffee([0., 0., 0.], 26., 0.5),
        Mishap::Storm => {
            // The cloud and the stroke, without all the way down to the street.
            let mut shapes = guests::storm([0., 0., 0.], 1., 1., 0.3);
            shapes.iter_mut().for_each(|s| {
                s.points.iter_mut().for_each(|p| {
                    if p[1] > -236. {
                        p[1] = -236. + (p[1] + 236.) * 0.46;
                    }
                });
            });
            shapes
        }
        Mishap::Outage => {
            // A lamp that has gone out, and why.
            let mut shapes = nexmap_running::props::device(Light.into(), [0., 0., 0.], 60.).shapes;
            shapes.retain(|s| {
                !(s.tone == Hue::Art(Print) && s.edge == Edge::None && s.bounds()[1] < 0.)
                    || s.bounds()[3] > 0.
            });
            shapes.iter_mut().for_each(|s| s.owner = 0);
            shapes
        }
        Mishap::Pulled(_) => {
            let line: Vec<_> =
                through(&[[-52., -30.], [-36., -31.], [-20., -18.], [-14., 4.], [-2., 16.], [10., 8.]]);
            let mut shapes = vec![
                Shape::new(stroke(&line, |_| 5.4), Hue::Cloth).shade(0.8).edge(Edge::Hair),
                Shape::new(round_rect(38., -26., 40., 40., 5., 5), Hue::Wall).shade(0.95).edge(Edge::Hair),
                Shape::new(
                    vec![
                        [48., -16.],
                        [68., -16.],
                        [68., 2.],
                        [63., 2.],
                        [63., 7.],
                        [53., 7.],
                        [53., 2.],
                        [48., 2.],
                    ],
                    Hue::Road,
                )
                .shade(0.),
            ];
            let turn = -0.6f32;
            let put = |p: Pt| {
                [12. + p[0] * turn.cos() - p[1] * turn.sin(), 6. + p[0] * turn.sin() + p[1] * turn.cos()]
            };
            let part = |points: &[Pt]| points.iter().map(|p| put(*p)).collect::<Vec<_>>();
            shapes.push(
                Shape::new(part(&[[-3., -6.], [16., -6.], [16., 6.], [-3., 6.]]), Hue::Skin)
                    .shade(0.9)
                    .edge(Edge::Hair),
            );
            shapes.push(
                Shape::new(part(&[[0., -6.], [12., -10.], [10., -6.]]), Hue::Skin)
                    .shade(0.4)
                    .edge(Edge::Hair),
            );
            for i in 0..4 {
                let y = -4.2 + i as f32 * 2.8;
                shapes.push(Shape::new(
                    part(&[[11., y - 0.7], [16., y - 0.7], [16., y + 0.7], [11., y + 0.7]]),
                    Hue::Warning,
                ));
            }
            shapes
        }
    }
}

impl Render for Rooms {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.refresh(cx);
        self.keep_time(window, cx);
        if self.alone {
            return self.stage(cx).into_any_element();
        }
        let empty = self.scene.setting.rooms.is_empty();
        let side = (!empty).then(|| self.side(window, cx).into_any_element());
        let header = self.header(window, cx).into_any_element();
        let nothing = empty.then(|| self.nothing(cx).into_any_element());
        div()
            .size_full()
            .key_context(act::ROOMS)
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .on_action(cx.listener(|this, _: &act::PutBack, _, cx| this.mend(cx)))
            .on_action(cx.listener(|this, _: &act::Fit, _, cx| {
                (this.fits, this.near) = (true, None);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &act::ZoomIn, _, cx| this.zoom(1.25, None, cx)))
            .on_action(cx.listener(|this, _: &act::ZoomOut, _, cx| this.zoom(1. / 1.25, None, cx)))
            .on_action(cx.listener(|this, _: &act::Undo, _, cx| {
                this.session.update(cx, |s, cx| s.undo(cx));
            }))
            .on_action(cx.listener(|this, _: &act::Redo, _, cx| {
                this.session.update(cx, |s, cx| s.redo(cx));
            }))
            .on_action(cx.listener(|this, _: &act::Right, _, cx| this.step(false, cx)))
            .on_action(cx.listener(|this, _: &act::Down, _, cx| this.step(false, cx)))
            .on_action(cx.listener(|this, _: &act::Left, _, cx| this.step(true, cx)))
            .on_action(cx.listener(|this, _: &act::Up, _, cx| this.step(true, cx)))
            .on_action(cx.listener(|this, _: &act::Unplug, _, cx| this.pull(this.hover, cx)))
            .on_action(cx.listener(|_, _: &act::ToPlan, _, cx| cx.emit(RoomsEvent::Plan(None))))
            .on_action(cx.listener(|_, _: &act::ToSheet, _, cx| cx.emit(RoomsEvent::Sheet)))
            .child(header)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when(!empty, |el| el.child(self.stage(cx)))
                    .children(side)
                    .children(nothing),
            )
            .into_any_element()
    }
}

impl crate::beneath::Beneath for Rooms {
    fn something_at(&self, at: Point<Pixels>, _: &App) -> bool {
        self.aim(at).is_some()
    }

    fn is_framing(&self) -> bool {
        self.hover.is_some()
    }

    fn carry(&mut self, by: Point<Pixels>, cx: &mut Context<Self>) {
        self.eye.at = (self.eye.at.0 + f32::from(by.x), self.eye.at.1 + f32::from(by.y));
        (self.fits, self.near) = (false, None);
        cx.notify();
    }

    fn stands(&self, _: &App) -> String {
        format!("{:?} {:?}", self.eye, self.tale.mishap)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::collections::HashMap;

    // By name, as all of it would bring another `test` along.
    use gpui_kit::{
        AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext, component::ThemeMode, point,
        px, size,
    };
    use nexmap_art::{Pt, solid::project};
    use nexmap_model::Document;
    use nexmap_plan::templates;
    use nexmap_running::{
        examples,
        page::{NOBODY, Shape, Tone as Hue},
        people::person,
        scene::{What, cable_at},
        services::{Models, Piece, shelf},
        sizes,
        tale::Mishap,
    };

    use super::{
        super::{outline::Under, paint::Eye},
        Aim, Rooms,
    };
    use crate::editor::Session;

    fn open(cx: &mut TestAppContext, design: Document) -> (Entity<Rooms>, &mut VisualTestContext) {
        let (rooms, cx) = cx.add_window_view(|_, cx| {
            let session = cx.new(|_| Session::new(design));
            Rooms::new(session, cx)
        });
        cx.simulate_resize(size(px(1280.), px(800.)));
        draw(cx);
        (rooms, cx)
    }

    fn init(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(ThemeMode::Dark, cx);
            cx.set_reduce_motion(true);
        });
    }

    fn draw(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }

    /// Paints everything from back to front on squares of a few pixels, as the screen does, and
    /// says whose the last paint on each is. Knows nothing of how the pointer looks for it.
    fn painted(rooms: &Rooms) -> HashMap<(i32, i32), Under> {
        const STEP: f32 = 5.;
        let (scene, eye) = (rooms.seen(), rooms.eye);
        let mut out: HashMap<(i32, i32), Under> = HashMap::new();
        let mut models = Models::default();
        for item in &scene.items {
            let shapes: Vec<(Shape, Option<Under>)> = match &item.what {
                What::Still(solid) => {
                    let whose = |s: &Shape| match (s.owner, s.tone) {
                        // A thin cord in a rack. It is not said whose that is.
                        (NOBODY, Hue::Own(_)) => None,
                        (NOBODY, _) => Some(Under::Other),
                        (node, _) => Some(Under::Node(usize::from(node))),
                    };
                    solid.shapes.iter().map(|s| (s.clone(), whose(s))).collect()
                }
                What::Person(who) => {
                    let (own, at, figure) = &scene.setting.people[*who];
                    let node = Under::Node(scene.people[*own].node);
                    let shapes = person(*at, figure, 0., 0.).shapes;
                    shapes.into_iter().map(|s| (s, Some(node))).collect()
                }
                What::Shelf(index) => {
                    let own = &scene.shelves[*index];
                    let node = own.node as u16;
                    let pieces: Vec<Piece> =
                        own.stacks.iter().map(|s| Piece { look: s.look, level: 1., owner: node }).collect();
                    let plain = eye.scale < 0.75;
                    let shapes = shelf(&mut models, own.place(), own.under, &pieces, (node, 1.), plain);
                    // Its dotted lines are looked through.
                    let whose = |s: &Shape| (s.tone != Hue::Muted).then_some(Under::Node(own.node));
                    shapes.into_iter().map(|s| (s.clone(), whose(&s))).collect()
                }
                What::Cable { run, from, to } => {
                    let way = &scene.runs[*run];
                    let shapes = cable_at(&way.points[*from..=*to], way.look, 1., eye.scale);
                    shapes.into_iter().map(|s| (s, Some(Under::Lead(way.lead)))).collect()
                }
                What::Guest | What::Digger | What::Coffee => Vec::new(),
            };
            for (shape, whose) in shapes {
                let clear = shape.opacity < 0.5 && !matches!(whose, Some(Under::Lead(_)));
                let Some(whose) = whose.filter(|_| shape.fill && !clear) else { continue };
                let line: Vec<(f32, f32)> = shape.points.iter().map(|p| eye.place(*p)).collect();
                let (lo, hi) = line.iter().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p.1), h.max(p.1)));
                let mut row = (lo.max(0.) / STEP).ceil() as i32;
                while row as f32 * STEP <= hi.min(rooms.size.1) {
                    let y = row as f32 * STEP;
                    // Where the outline crosses this row, and which way.
                    let mut ends: Vec<(f32, i32)> = Vec::new();
                    for (i, a) in line.iter().enumerate() {
                        let b = line[(i + 1) % line.len()];
                        if (a.1 <= y) != (b.1 <= y) {
                            let x = a.0 + (y - a.1) * (b.0 - a.0) / (b.1 - a.1);
                            ends.push((x, if b.1 > a.1 { 1 } else { -1 }));
                        }
                    }
                    ends.sort_by(|a, b| a.0.total_cmp(&b.0));
                    let mut turns = 0;
                    for pair in ends.windows(2) {
                        turns += pair[0].1;
                        let first = (pair[0].0.max(0.) / STEP).ceil() as i32;
                        let last = (pair[1].0.min(rooms.size.0) / STEP).floor() as i32;
                        if turns != 0 {
                            out.extend((first..=last).map(|column| ((column, row), whose)));
                        }
                    }
                    row += 1;
                }
            }
        }
        let all = out.into_iter().map(|((x, y), whose)| ((x * STEP as i32, y * STEP as i32), whose));
        // The very edge belongs to what is beside the drawing.
        all.filter(|((x, y), _)| (*x as f32) < rooms.size.0 - 1. && (*y as f32) < rooms.size.1 - 1.).collect()
    }

    fn look(rooms: &Entity<Rooms>, scale: Option<f32>, cx: &mut VisualTestContext) {
        rooms.update(cx, |rooms, cx| {
            rooms.fits = scale.is_none();
            if let Some(scale) = scale {
                // What stands on shelves in the middle, or else all of it.
                let b = rooms.scene.bounds;
                let mid = rooms
                    .scene
                    .shelves
                    .first()
                    .map_or([(b[0] + b[2]) / 2., (b[1] + b[3]) / 2.], |s| project(s.mid));
                let (w, h) = rooms.size;
                rooms.eye = Eye { scale, at: (w / 2. - mid[0] * scale, h / 2. - mid[1] * scale) };
            }
            cx.notify();
        });
        draw(cx);
    }

    fn check(name: &str, design: Document, cx: &mut TestAppContext) {
        let (rooms, cx) = open(cx, design);
        let looks = rooms.read_with(cx, |rooms, _| rooms.blocks.len());
        for block in 0..looks.min(4) {
            rooms.update(cx, |rooms, cx| rooms.go(block, cx));
            for scale in [None, Some(0.55), Some(1.1), Some(3.)] {
                look(&rooms, scale, cx);
                let all = rooms.read_with(cx, |rooms, _| painted(rooms));
                let mut nodes: HashMap<usize, Vec<(i32, i32)>> = HashMap::new();
                rooms.read_with(cx, |rooms, _| {
                    for (at, whose) in &all {
                        let p = rooms.origin + point(px(at.0 as f32), px(at.1 as f32));
                        if *whose != Under::Other {
                            // On the very line between two things it may be either.
                            let by = [(0., 0.), (0.2, 0.), (-0.2, 0.), (0., 0.2), (0., -0.2)];
                            let found = by.map(|(x, y)| rooms.under(p + point(px(x), px(y))));
                            assert!(
                                found.contains(&Some(*whose)),
                                "{name}, {scale:?}, at {at:?}: {found:?}, not {whose:?}"
                            );
                        }
                        if let Under::Node(node) = whose {
                            nodes.entry(*node).or_default().push(*at);
                        }
                    }
                });
                // With the pointer: it is framed, and that is what is pulled.
                let mut nodes: Vec<_> = nodes.into_iter().collect();
                nodes.sort_by_key(|n| n.0);
                for (node, mut points) in nodes.into_iter().take(5) {
                    points.sort_unstable();
                    // What lies under the buttons is not pressed there.
                    let origin = rooms.read_with(cx, |r, _| r.origin);
                    let corner = cx.debug_bounds("rooms-corner").unwrap();
                    points.retain(|at| !corner.contains(&(origin + point(px(at.0 as f32), px(at.1 as f32)))));
                    if points.is_empty() {
                        continue;
                    }
                    let at = points[points.len() / 2];
                    let p = rooms.read_with(cx, |r, _| r.origin + point(px(at.0 as f32), px(at.1 as f32)));
                    cx.simulate_mouse_move(p, None, Modifiers::default());
                    let lead = rooms.read_with(cx, |rooms, _| {
                        let lead = rooms.lead_of(node);
                        assert_eq!(rooms.hover, lead.map(|_| Aim::Node(node)), "{name}");
                        // The frame is round the very place that is pressed.
                        let lines = rooms.outlines().round(node, 4. / rooms.eye.scale);
                        let on = rooms.eye.back((at.0 as f32, at.1 as f32));
                        let round = |line: &Vec<Pt>| {
                            line.iter().enumerate().all(|(i, a)| {
                                let b = line[(i + 1) % line.len()];
                                (b[0] - a[0]) * (on[1] - a[1]) - (b[1] - a[1]) * (on[0] - a[0]) >= 0.
                            })
                        };
                        assert!(lead.is_none() || lines.iter().any(round), "{name}");
                        lead
                    });
                    cx.simulate_click(p, Modifiers::default());
                    let mishap = rooms.read_with(cx, |rooms, _| rooms.tale.mishap);
                    assert_eq!(mishap, lead.map(Mishap::Pulled), "{name}, {scale:?}");
                    rooms.update(cx, |rooms, cx| rooms.mend(cx));
                    draw(cx);
                    look(&rooms, scale, cx);
                }
            }
        }
    }

    #[gpui_kit::test]
    fn every_bit_that_is_seen_is_pressed_in_the_samples(cx: &mut TestAppContext) {
        init(cx);
        for (name, design) in [
            ("home", examples::home()),
            ("office", examples::office()),
            ("bare", examples::bare()),
            ("large", examples::large(60, 540)),
            ("larger", examples::large(200, 600)),
            ("small office", sizes::small_office()),
            ("lab", sizes::lab()),
            ("larger lab", sizes::larger_lab()),
            ("an office", sizes::office()),
            ("three sites", sizes::three_sites()),
        ] {
            check(name, design, cx);
        }
    }

    #[gpui_kit::test]
    fn every_bit_that_is_seen_is_pressed_in_the_templates(cx: &mut TestAppContext) {
        init(cx);
        for template in templates::TEMPLATES {
            check(template.key, templates::build(template.key).unwrap(), cx);
        }
    }

    /// Only one plug of a transfer switch could be pulled, whichever way it was tried.
    #[gpui_kit::test]
    fn both_plugs_of_a_machine_are_within_reach(cx: &mut TestAppContext) {
        init(cx);
        for text in [
            include_str!("../../../../advice/tests/power/atsroom3.nexmap"),
            include_str!("../../../../advice/tests/power/new1.nexmap"),
        ] {
            let design = nexmap_model::load(text.as_bytes()).unwrap().document;
            let (rooms, cx) = open(cx, design);
            rooms.update(cx, |rooms, cx| {
                let is_switch =
                    |n: &nexmap_running::net::Node| ["ATS", "Transfer switch"].contains(&&*n.name);
                let node = rooms.net.nodes.iter().position(is_switch).unwrap();
                let leads = rooms.leads_of(node);
                assert_eq!(leads.len(), 2);
                for (n, lead) in leads.iter().enumerate() {
                    rooms.pull(Some(Aim::Node(node)), cx);
                    assert_eq!(rooms.tale.mishap, Some(Mishap::Pulled(*lead)));
                    assert_eq!(rooms.tale.upset.pulled.len(), n + 1, "the one before stays out");
                }
                assert!(!rooms.tale.state.up[node], "with both out it is off");
                rooms.pull(Some(Aim::Lead(leads[0])), cx);
                assert!(rooms.tale.state.up[node] && !rooms.is_calm(), "one is back, and one is out");
                rooms.pull(Some(Aim::Lead(leads[0])), cx);
                rooms.pull(Some(Aim::Node(node)), cx);
                assert!(rooms.is_calm(), "and then both are back");
                // Where both come out of the wall, each of them is seen and can be hit.
                if leads.iter().all(|l| rooms.net.leads[*l].from == 0) {
                    let all = painted(rooms);
                    for lead in leads {
                        assert!(all.values().filter(|w| **w == Under::Lead(lead)).count() > 5, "{lead}");
                    }
                }
            });
        }
    }

    /// Whatever has come under the pointer without being framed is framed first.
    #[gpui_kit::test]
    fn nothing_is_pulled_that_was_not_framed(cx: &mut TestAppContext) {
        init(cx);
        let (rooms, cx) = open(cx, examples::office());
        rooms.update(cx, |rooms, cx| {
            let all = painted(rooms);
            let mut all: Vec<_> = all.into_iter().filter(|a| matches!(a.1, Under::Lead(_))).collect();
            all.sort_by_key(|a| a.0);
            let ((x, y), whose) = all[all.len() / 2];
            let p = rooms.origin + point(px(x as f32), px(y as f32));
            rooms.press(p, cx);
            assert!(rooms.is_calm() && rooms.hover.is_some());
            rooms.press(p, cx);
            let Under::Lead(lead) = whose else { unreachable!() };
            assert_eq!(rooms.tale.mishap, Some(Mishap::Pulled(lead)));
            assert!(!rooms.round_lead(lead).is_empty());
        });
    }
}
