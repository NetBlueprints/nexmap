//! The one place that decides what moves, for how long, and when another frame is asked
//! for. Nothing else in the app starts a movement or asks for frames, and a test sees to it.
//!
//! The rules. Motion says where something came from or went, or that it worked. What is
//! done counts at once, and only the picture follows. When nothing moves, no frame is asked
//! for. Colour, words and shape say the same without it.

use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{
    base::{ReduceMotionPreference, Spring, input::CursorBlink, set_reduce_motion_preference},
    component::{Theme, button::Button, spinner::Spinner},
    *,
};

use crate::settings::{self, Motion as Wish};

/// How much may move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Everything is simply there. No fading, no blinking, and a wait says so in words.
    Off,
    /// Only fades and colours. Nothing changes its place on the way.
    Subtle,
    Full,
}

/// Everything there is that moves. How long each takes is here and nowhere else.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Beat {
    /// The frame round what was just selected.
    Frame,
    /// The tick in a box.
    Tick,
    /// A device or a piece of gear that was just added.
    Settle,
    /// What was deleted.
    Gone,
    /// The mark under the tab or the choice that is on.
    Mark,
    /// A dialog, a menu or a message.
    Open,
    /// The dimmed ground behind one, as it goes.
    Close,
    /// A link that was just made.
    Link,
    /// The ring on the device that a link would join, and the one the keyboard is on.
    Ring,
    /// The dot on a device that has a task.
    Dot,
    /// Gear going the last bit into its place.
    Slot,
    /// Gear that is refused.
    Refuse,
    /// Things that an edit or Undo put somewhere else.
    Glide,
    /// The view of a drawing, a rack or a room.
    Camera,
    /// A path being followed from its start to its end.
    Trace,
    /// Light that goes out, or comes back.
    Light,
    /// A number that changed.
    Count,
    /// The example beside the setting.
    Example,
}

impl Beat {
    pub const ALL: [Self; 18] = [
        Self::Frame,
        Self::Tick,
        Self::Settle,
        Self::Gone,
        Self::Mark,
        Self::Open,
        Self::Close,
        Self::Link,
        Self::Ring,
        Self::Dot,
        Self::Slot,
        Self::Refuse,
        Self::Glide,
        Self::Camera,
        Self::Trace,
        Self::Light,
        Self::Count,
        Self::Example,
    ];

    /// How long it takes, in thousandths of a second, and how much motion it needs.
    fn plan(self) -> (u64, Level) {
        use Level::{Full, Subtle};
        match self {
            Self::Frame => (80, Subtle),
            Self::Tick => (100, Subtle),
            Self::Settle => (120, Subtle),
            Self::Gone => (100, Subtle),
            Self::Mark => (140, Full),
            Self::Open => (180, Subtle),
            Self::Close => (120, Subtle),
            Self::Link => (160, Subtle),
            Self::Ring => (120, Subtle),
            Self::Dot => (180, Subtle),
            Self::Slot => (110, Full),
            Self::Refuse => (180, Full),
            Self::Glide => (240, Full),
            Self::Camera => (320, Full),
            Self::Trace => (600, Full),
            Self::Light => (260, Subtle),
            Self::Count => (200, Full),
            Self::Example => (320, Subtle),
        }
    }
}

/// What the person's choice, the system and the computer together allow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Motion(Level);

impl Motion {
    pub fn of(cx: &App) -> Self {
        // Off is only ever the person's own wish. The rest the kit knows: it follows the
        // system, and its own parts ask it too.
        if settings::with(cx, |s| s.motion) == Wish::Off {
            Self(Level::Off)
        } else if cx.reduce_motion() {
            Self(Level::Subtle)
        } else {
            Self(Level::Full)
        }
    }

    /// Nothing at all, for what has to be there at once whatever was chosen.
    pub fn still() -> Self {
        Self(Level::Off)
    }

    #[cfg(test)]
    pub fn at(level: Level) -> Self {
        Self(level)
    }

    pub fn level(self) -> Level {
        self.0
    }

    /// Whether anything may change its place on the way.
    pub fn moves(self) -> bool {
        self.0 == Level::Full
    }

    /// How long this takes now. Zero when it is simply there.
    pub fn time(self, beat: Beat) -> Duration {
        let (thousandths, least) = beat.plan();
        if self.0 >= least { Duration::from_millis(thousandths) } else { Duration::ZERO }
    }
}

/// Something on its way since a moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    pub beat: Beat,
    pub since: Instant,
}

impl Run {
    pub fn new(beat: Beat, since: Instant) -> Self {
        Self { beat, since }
    }

    /// How much of its time has gone, 0 to 1. It is 1 at once where it does not play, so a
    /// change of the setting ends what is under way.
    pub fn at(&self, now: Instant, motion: Motion) -> f32 {
        let time = motion.time(self.beat);
        if time.is_zero() {
            return 1.;
        }
        (now.saturating_duration_since(self.since).as_secs_f32() / time.as_secs_f32()).min(1.)
    }

    /// How far it has come, 0 to 1: fast, then soft.
    pub fn way(&self, now: Instant, motion: Motion) -> f32 {
        come(self.at(now, motion))
    }

    pub fn is_over(&self, now: Instant, motion: Motion) -> bool {
        self.at(now, motion) >= 1.
    }
}

/// The curve of whatever comes or goes somewhere: fast, then soft.
pub fn come(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}

/// The curve of what leaves: it lets go softly and is then gone.
pub fn leave(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t
}

/// The curve of a line that is followed, at an even pace with soft ends.
pub fn follow(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// The curve of what is put down: a touch too far, and back. Never by more than 4 %.
pub fn settle(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    // A damped swing that ends exactly at 1.
    1. - (1. - t) * (1. - t) * (1. - t * 1.9)
}

pub fn between(from: f64, to: f64, way: f32) -> f64 {
    from + (to - from) * f64::from(way)
}

// ---- frames --------------------------------------------------------------------

/// Asks for the next frame while something is on its way.
pub fn go_on(window: &Window) {
    window.request_animation_frame();
}

/// Asks for one more frame, to draw with something that is only known now. Not a movement:
/// it is there with every setting.
pub fn once_more(window: &Window) {
    window.request_animation_frame();
}

/// Does something just before the next frame. Not a movement either.
pub fn next_frame(window: &Window, then: impl FnOnce(&mut Window, &mut App) + 'static) {
    window.on_next_frame(then);
}

/// The same for a view.
pub fn next_in<T: 'static>(
    window: &mut Window,
    cx: &Context<T>,
    then: impl FnOnce(&mut T, &mut Window, &mut Context<T>) + 'static,
) {
    cx.on_next_frame(window, then);
}

// ---- things that come ------------------------------------------------------------

/// How far along something is as it is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way {
    /// From 0, not there, to 1.
    pub clear: f32,
    /// How much of its way it still has before it, 1 to 0. Always 0 where nothing may move.
    pub left: f32,
}

/// As clear as this, 0 to 1. Its shadow comes last: a card that is still seen through would
/// not hide it, and it would lie on the card as a grey slab.
pub fn clear<E: Styled>(mut el: E, share: f32) -> E {
    if share < 1.
        && let Some(shadows) = &mut el.style().box_shadow
    {
        for shadow in shadows.iter_mut() {
            shadow.color = shadow.color.opacity(share.powi(3));
        }
    }
    el.opacity(share)
}

/// Something that comes into its place when it is first drawn.
pub struct Comes<E> {
    id: ElementId,
    beat: Beat,
    element: Option<E>,
    draw: Box<dyn Fn(E, Way) -> E>,
    /// It is the card over a ground that [`dims`].
    card: bool,
}

impl<E> Comes<E> {
    /// Says that this is the card over a ground that [`dims`], which goes with it.
    pub fn card(self) -> Self {
        Self { card: true, ..self }
    }
}

pub trait MotionExt: IntoElement + Sized + 'static {
    /// Comes once, as `draw` says, when an element with this id is first drawn.
    fn comes(
        self,
        id: impl Into<ElementId>,
        beat: Beat,
        draw: impl Fn(Self, Way) -> Self + 'static,
    ) -> Comes<Self> {
        Comes { id: id.into(), beat, element: Some(self), draw: Box::new(draw), card: false }
    }

    /// A card over the window. Fades in over the last few pixels to its place, from below or, with less than
    /// nothing, from above: from where the thing that opened it is.
    fn opens(self, id: impl Into<ElementId>, from: f32) -> Comes<Self>
    where
        Self: Styled,
    {
        self.comes(id, Beat::Open, move |el, way| clear(el, way.clear).mt(px(from * way.left))).card()
    }

    /// Shows how much of a time is left, or of a wait that nobody knows the end of. With less
    /// motion it stands still.
    fn lasts(
        self,
        id: impl Into<ElementId>,
        time: Duration,
        again: bool,
        cx: &App,
        draw: impl Fn(Self, f32) -> Self + 'static,
    ) -> AnyElement {
        if !Motion::of(cx).moves() {
            return self.into_any_element();
        }
        // Slow enough that half the frames of a screen do.
        let animation = Animation::new(time).with_max_fps(30.);
        let animation = if again { animation.repeat() } else { animation };
        self.with_animation(id, animation, draw).into_any_element()
    }
}

impl<E: IntoElement + 'static> MotionExt for E {}

impl<E: IntoElement + 'static> Element for Comes<E> {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, AnyElement) {
        let (now, motion) = (cx.background_executor().now(), Motion::of(cx));
        let fresh = Run::new(self.beat, now);
        let run = match id {
            Some(id) => window.with_element_state(id, |held: Option<Run>, _| {
                let run = held.unwrap_or(fresh);
                (run, run)
            }),
            None => fresh,
        };
        if !run.is_over(now, motion) {
            go_on(window);
        }
        let clear = run.way(now, motion);
        let way = Way { clear, left: if motion.moves() { 1. - clear } else { 0. } };
        let element = self.element.take().map(|el| (self.draw)(el, way).into_any_element());
        let mut element = element.unwrap_or_else(|| Empty.into_any_element());
        (element.request_layout(window, cx), element)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        element: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.card {
            cx.default_global::<Over>().now = Some(bounds);
        }
        element.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        element: &mut AnyElement,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        element.paint(window, cx);
    }
}

/// A figure that says so when it changes: it counts to its new value and glows once. One that
/// is first seen is simply there, so only what happens in front of somebody shows.
pub struct Figure {
    id: ElementId,
    text: SharedString,
    draw: Box<dyn Fn(SharedString, f32) -> AnyElement>,
}

/// `draw` is given the text for now and how bright its glow is, 0 to 1.
pub fn figure(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    draw: impl Fn(SharedString, f32) -> AnyElement + 'static,
) -> Figure {
    Figure { id: id.into(), text: text.into(), draw: Box::new(draw) }
}

#[derive(Clone)]
struct Counting {
    text: SharedString,
    /// What it was, and since when it is something else.
    from: Option<(SharedString, Instant)>,
}

/// The number that a text begins with, how many places it has, and what follows it.
fn number(text: &str) -> Option<(f64, usize, &str)> {
    let end = text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len());
    let (digits, rest) = text.split_at(end);
    // Thousands that are set apart would have to be put together again.
    if rest.starts_with([',', '\u{202f}', '\u{a0}']) {
        return None;
    }
    let places = digits.split_once('.').map_or(0, |(_, after)| after.len());
    Some((digits.parse().ok()?, places, rest))
}

/// A text on its way from one number to another. Words are there at once.
fn counted(from: &str, to: &str, way: f32) -> String {
    match (number(from), number(to)) {
        (Some((a, ..)), Some((b, places, rest))) if way < 1. => {
            format!("{:.places$}{rest}", between(a, b, way))
        }
        _ => to.to_owned(),
    }
}

impl Element for Figure {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, AnyElement) {
        let (now, motion) = (cx.background_executor().now(), Motion::of(cx));
        let text = self.text.clone();
        let from = id.and_then(|id| {
            window.with_element_state(id, |held: Option<Counting>, _| {
                let held = match held {
                    Some(held) if held.text == text => held,
                    Some(held) => Counting { from: Some((held.text, now)), text },
                    None => Counting { from: None, text },
                };
                (held.from.clone(), held)
            })
        });
        let (mut text, mut glow) = (self.text.clone(), 0.);
        if let Some((from, since)) = from {
            let (count, light) = (Run::new(Beat::Count, since), Run::new(Beat::Light, since));
            glow = 1. - light.way(now, motion);
            text = counted(&from, &text, count.way(now, motion)).into();
            if !count.is_over(now, motion) || !light.is_over(now, motion) {
                go_on(window);
            }
        }
        let mut element = (self.draw)(text, glow);
        (element.request_layout(window, cx), element)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        element: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        element.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        element: &mut AnyElement,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        element.paint(window, cx);
    }
}

/// What stands over the window in this frame, if anything does: its card.
#[derive(Default)]
struct Over {
    /// In the frame that is being made.
    now: Option<Bounds<Pixels>>,
    /// In the one before it.
    was: Option<Bounds<Pixels>>,
    goes: Option<Run>,
}

impl Global for Over {}

/// The dimmed ground behind something that opened over the window. The first child of what
/// covers it. [`clears`] takes it away again.
pub fn dims(id: impl Into<ElementId>, cx: &App) -> impl IntoElement {
    let ground = component::ActiveTheme::theme(cx).overlay;
    let seen = canvas(
        |_, _, cx| {
            cx.default_global::<Over>().now.get_or_insert_default();
        },
        |_, (), _, _| {},
    );
    let ground = div().absolute().inset_0().bg(ground).child(seen.absolute());
    ground.comes(id, Beat::Open, |el, way| el.opacity(way.clear))
}

/// Lets go of what stood over the window: its ground and its empty card fade for a moment.
/// They are only paint. What is behind them is in use from the first moment, and no press or
/// key goes to something that is on its way out. The last child of the window.
pub fn clears() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |bounds, (), window, cx| {
            let (now, motion) = (cx.background_executor().now(), Motion::of(cx));
            let over = cx.default_global::<Over>();
            if let Some(card) = over.now.take() {
                (over.was, over.goes) = (Some(card), None);
                return;
            }
            let Some(card) = over.was else { return };
            let run = *over.goes.get_or_insert(Run::new(Beat::Close, now));
            if run.is_over(now, motion) {
                (over.was, over.goes) = (None, None);
                return;
            }
            go_on(window);
            let left = 1. - run.way(now, motion);
            let theme = component::ActiveTheme::theme(cx);
            let (ground, paper, edge, round) = (theme.overlay, theme.popover, theme.border, theme.radius_lg);
            window.paint_quad(fill(bounds, ground.opacity(left)));
            if card.size.width > px(0.) {
                window.paint_quad(quad(
                    card,
                    round,
                    paper.opacity(left * left),
                    px(1.),
                    edge.opacity(left * left),
                    BorderStyle::Solid,
                ));
            }
        },
    )
    .absolute()
    .inset_0()
}

// ---- the mark of what is chosen ----------------------------------------------------

/// How the mark of a row of choices looks.
#[derive(Clone, Copy)]
pub struct MarkLook {
    pub ground: Hsla,
    pub edge: Hsla,
    pub corners: Pixels,
}

impl MarkLook {
    /// A line under or beside what is chosen.
    pub fn line(colour: Hsla) -> Self {
        Self { ground: colour, edge: transparent_black(), corners: px(0.) }
    }
}

type Place = Option<(u64, Bounds<Pixels>)>;

#[derive(Clone, Copy, PartialEq)]
struct Slide {
    key: u64,
    from: Bounds<Pixels>,
    to: Bounds<Pixels>,
    run: Run,
}

/// The mark of the one that is chosen in a row of tabs or choices. It slides from the last
/// one to the next, so that one sees what changed.
///
/// The row has [`Mark::under`] as its first child, and the one that is chosen has
/// [`Mark::here`], as large as the mark is to be.
#[derive(Clone)]
pub struct Mark {
    id: ElementId,
    /// Which one it is on, and where that is in this frame.
    place: Rc<Cell<Place>>,
}

impl Mark {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into(), place: Rc::default() }
    }

    /// Goes into the one that is chosen, whose place it finds out. `key` tells it from the
    /// others of its row.
    pub fn here(&self, key: impl std::hash::Hash) -> Canvas<()> {
        // As large as the choice with its edge, unless it is told otherwise.
        use std::hash::{DefaultHasher, Hasher as _};
        let mut hasher = DefaultHasher::new();
        key.hash(&mut hasher);
        let (key, place) = (hasher.finish(), self.place.clone());
        canvas(move |bounds, _, _| place.set(Some((key, bounds))), |_, (), _, _| {}).absolute().inset(px(-1.))
    }

    /// Draws the mark, below everything else in the row.
    pub fn under(&self, look: MarkLook) -> impl IntoElement + use<> {
        let (id, place) = (self.id.clone(), self.place.clone());
        canvas(
            |_, _, _| (),
            move |row, (), window, cx| {
                let Some((key, now_at)) = place.take() else { return };
                // Where it is in the row, which may itself be moved or scrolled.
                let to = now_at - row.origin;
                let (now, motion) = (cx.background_executor().now(), Motion::of(cx));
                let shown = window.with_global_id(id, |id, window| {
                    window.with_element_state(id, |held: Option<Slide>, _| {
                        let still = Slide { key, from: to, to, run: Run::new(Beat::Mark, now) };
                        let slide = match held {
                            // A row that gets wider takes its mark along.
                            Some(held) if held.key == key => Slide { to, ..held },
                            Some(held) => Slide { from: held.shown(now, motion), ..still },
                            None => Slide { run: Run::new(Beat::Mark, now - Beat::Mark.longest()), ..still },
                        };
                        (slide, slide)
                    })
                });
                if !shown.run.is_over(now, motion) {
                    go_on(window);
                }
                let at = shown.shown(now, motion) + row.origin;
                window.paint_quad(quad(
                    at,
                    look.corners,
                    look.ground,
                    if look.edge.a > 0. { px(1.) } else { px(0.) },
                    look.edge,
                    BorderStyle::Solid,
                ));
            },
        )
        .absolute()
        .inset_0()
    }
}

/// The tick in a box, drawn from its beginning to its end when it is set. One that is there
/// already when the box is first seen is simply there.
pub fn ticks(id: impl Into<ElementId>, on: bool, colour: Hsla, side: f32) -> impl IntoElement {
    tick(id.into(), on, false, colour, side)
}

/// The same for one that says that something was just done: it is drawn when it is first seen.
pub fn ticks_off(id: impl Into<ElementId>, colour: Hsla, side: f32) -> impl IntoElement {
    tick(id.into(), true, true, colour, side)
}

fn tick(id: ElementId, on: bool, fresh: bool, colour: Hsla, side: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| {
            let (now, motion) = (cx.background_executor().now(), Motion::of(cx));
            let run = window.with_global_id(id, |id, window| {
                window.with_element_state(id, |held: Option<(bool, Option<Run>)>, _| {
                    let held = match held {
                        Some((was, run)) if was == on => (on, run),
                        Some(_) if on => (on, Some(Run::new(Beat::Tick, now))),
                        None if on && fresh => (on, Some(Run::new(Beat::Tick, now))),
                        _ => (on, None),
                    };
                    (held.1, held)
                })
            });
            if !on {
                return;
            }
            let share = run.map_or(1., |run| run.at(now, motion));
            if share < 1. {
                go_on(window);
            }
            // The app's own sign for it, on its grid of 24.
            const SIGN: [(f32, f32); 3] = [(4.5, 12.5), (9.5, 17.5), (19.5, 6.5)];
            let at = |(x, y): (f32, f32)| {
                bounds.origin + point(bounds.size.width * (x / 24.), bounds.size.height * (y / 24.))
            };
            let long = |i: usize| (SIGN[i].0 - SIGN[i + 1].0).hypot(SIGN[i].1 - SIGN[i + 1].1);
            // Where nothing may move, it fades.
            let (mut left, clear) =
                if motion.moves() { ((long(0) + long(1)) * share, 1.) } else { (f32::MAX, share) };
            let style = StrokeOptions {
                line_width: side / 24. * 1.9,
                line_join: LineJoin::Round,
                line_cap: LineCap::Round,
                ..Default::default()
            };
            let mut line = PathBuilder::stroke(px(style.line_width)).with_style(PathStyle::Stroke(style));
            line.move_to(at(SIGN[0]));
            for i in 0..2 {
                let part = (left / long(i)).clamp(0., 1.);
                let mix = |a: f32, b: f32| a + (b - a) * part;
                line.line_to(at((mix(SIGN[i].0, SIGN[i + 1].0), mix(SIGN[i].1, SIGN[i + 1].1))));
                left -= long(i);
                if left <= 0. {
                    break;
                }
            }
            if let Ok(line) = line.build() {
                window.paint_path(line, colour.opacity(clear));
            }
        },
    )
    .size(px(side))
}

impl Slide {
    fn shown(&self, now: Instant, motion: Motion) -> Bounds<Pixels> {
        let way = self.run.way(now, motion);
        let mix = |a: Pixels, b: Pixels| a + (b - a) * way;
        Bounds {
            origin: point(
                mix(self.from.origin.x, self.to.origin.x),
                mix(self.from.origin.y, self.to.origin.y),
            ),
            size: size(
                mix(self.from.size.width, self.to.size.width),
                mix(self.from.size.height, self.to.size.height),
            ),
        }
    }
}

impl Beat {
    /// How long it takes at most.
    fn longest(self) -> Duration {
        Duration::from_millis(self.plan().0)
    }
}

// ---- waiting ---------------------------------------------------------------------

/// The sign that something is being waited for. With less motion there is none: `words`
/// take its place where nothing beside it says so.
pub fn waits(words: Option<&'static str>, cx: &App) -> Option<AnyElement> {
    if Motion::of(cx).moves() {
        return Some(Spinner::new().into_any_element());
    }
    words.map(|words| crate::home::pieces::quiet(words, cx).into_any_element())
}

/// Whether the system, and nobody else, asks for less motion.
pub fn is_asked_by_system(cx: &App) -> bool {
    let without = cx.try_global::<NoCard>().is_some_and(|known| known.0);
    settings::with(cx, |s| s.motion) == Wish::System && cx.reduce_motion() && !without
}

/// A button that is at work on what it was pressed for.
pub fn at_work(button: Button, label: &'static str, busy: bool, cx: &App) -> Button {
    if !busy {
        return button.label(label);
    }
    let button = component::Disableable::disabled(button, true);
    if Motion::of(cx).moves() { button.label(label).loading(true) } else { button.label("Working\u{2026}") }
}

// ---- the setting -------------------------------------------------------------------

/// A computer without a graphics card draws each frame with its processor. It then gets less
/// motion by itself, unless the person has asked for all of it.
#[derive(Default)]
struct NoCard(bool);

impl Global for NoCard {}

/// Finds out how this window is drawn. Call once there is one.
pub fn watch(window: &Window, cx: &mut App) {
    let without = crate::ui::draws_without_a_card(window);
    if cx.try_global::<NoCard>().is_some_and(|known| known.0) != without {
        cx.set_global(NoCard(without));
        apply(cx);
    }
}

/// Makes the kit follow the setting too: its own parts, and the blinking of its text cursor.
pub fn apply(cx: &mut App) {
    let without = cx.try_global::<NoCard>().is_some_and(|known| known.0);
    // The kit reads and follows the system. Setting its flag directly would let a late
    // answer, as Linux gives, take the place of what the person chose.
    let wish = settings::with(cx, |s| s.motion);
    let preference = match wish {
        Wish::System if without => ReduceMotionPreference::Reduce,
        Wish::System => ReduceMotionPreference::System,
        Wish::Full => ReduceMotionPreference::Allow,
        Wish::Subtle | Wish::Off => ReduceMotionPreference::Reduce,
    };
    set_reduce_motion_preference(preference, cx);
    if cx.has_global::<Theme>() {
        let blink = if wish == Wish::Off || without {
            // A blinking cursor has the processor draw the whole window twice a second.
            CursorBlink::steady()
        } else {
            // After a while without a key it stays, and the app is at rest.
            CursorBlink::default().with_idle_timeout(Duration::from_secs(10))
        };
        Theme::update(cx, |theme| {
            theme.cursor_blink = blink;
            // The switches of the kit take as long as our own marks.
            theme.motion.spring_move = Spring::new(Beat::Mark.longest()).with_damping(0.9).with_epsilon(0.1);
        });
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use gpui_kit::{
        Bounds, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
        Styled as _, TestAppContext, VisualTestContext, Window, div, point, px, size,
    };

    use super::{
        Beat, Duration, Instant, Level, Motion, MotionExt as _, Run, Slide, Wish, come, counted, dims,
        follow, leave, settings, settle, waits,
    };

    /// What starts a movement or asks for a frame, in gpui and in the kit.
    const STARTERS: [&str; 14] = [
        "Animation::new",
        ".with_animation",
        ".with_animations",
        ".with_spring",
        "request_animation_frame",
        "on_next_frame",
        "Spinner",
        "Skeleton",
        "Shimmer",
        ".loading(",
        "Transition::new",
        "Presence::new",
        "Sequence::new",
        "reduce_motion()",
    ];

    #[test]
    fn nothing_else_starts_a_movement_or_asks_for_a_frame() {
        fn look(folder: &Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(folder).expect("the source").flatten() {
                let path = entry.path();
                if path.is_dir() {
                    look(&path, found);
                    continue;
                }
                if path.extension().is_none_or(|e| e != "rs") || path.ends_with("src/motion.rs") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).expect("a source file");
                for (i, line) in text.lines().enumerate() {
                    let code = line.split("//").next().unwrap_or_default();
                    if STARTERS.iter().any(|word| code.contains(word)) {
                        found.push(format!("{}:{}: {}", path.display(), i + 1, line.trim()));
                    }
                }
            }
        }
        let mut found = Vec::new();
        look(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut found);
        assert!(
            found.is_empty(),
            "These start a movement or ask for a frame by themselves. Use crate::motion, so that the \
             setting for motion holds for them too:\n{}",
            found.join("\n")
        );
    }

    #[test]
    fn everything_is_short_and_nothing_is_left_with_motion_off() {
        for beat in Beat::ALL {
            let time = |level| Motion(level).time(beat);
            assert_eq!(time(Level::Off), Duration::ZERO, "{beat:?}");
            assert!(time(Level::Subtle) <= time(Level::Full), "{beat:?}");
            let most = if beat == Beat::Trace { 600 } else { 320 };
            assert!((1..=most).contains(&time(Level::Full).as_millis()), "{beat:?}");
            let now = Instant::now();
            let run = Run::new(beat, now);
            assert!(run.is_over(now, Motion(Level::Off)));
            assert!(!run.is_over(now, Motion(Level::Full)));
            assert!(run.is_over(now + beat.longest(), Motion(Level::Full)));
        }
    }

    #[test]
    fn curves_begin_and_end_where_they_should_and_swing_by_little() {
        for curve in [come, leave, follow, settle] {
            assert_eq!((curve(0.), curve(1.), curve(-3.), curve(9.)), (0., 1., 0., 1.));
            let most = (0..=100).map(|t| curve(t as f32 / 100.)).fold(0., f32::max);
            assert!(most <= 1.04, "{most}");
        }
    }

    struct Card;

    impl Render for Card {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let sign = waits(Some("Working"), cx);
            let card = div().size(px(40.)).debug_selector(|| "card".into()).opens("card", 8.);
            div().size_full().child(dims("dims", cx)).child(card).children(sign)
        }
    }

    fn open(wish: Wish, cx: &mut TestAppContext) -> (Entity<Card>, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            settings::change(cx, |s| s.motion = wish);
        });
        cx.add_window_view(|_, _| Card)
    }

    /// Lets so much time go by, and says how many frames were asked for.
    fn pass(cx: &mut VisualTestContext, thousandths: u64) -> usize {
        cx.executor().advance_clock(Duration::from_millis(thousandths));
        cx.run_until_parked();
        let asked = cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
        asked
    }

    #[test]
    fn a_figure_counts_and_words_are_there_at_once() {
        assert_eq!(counted("60", "80", 0.5), "70");
        assert_eq!(counted("4 / 12U", "8 / 12U", 0.25), "5 / 12U");
        assert_eq!(counted("0.50 kW", "1.25 kW", 1.), "1.25 kW");
        assert_eq!(counted("0.50 kW", "1.50 kW", 0.5), "1.00 kW");
        assert_eq!(counted("None", "80", 0.5), "80");
        assert_eq!(counted("80", "Not yet", 0.1), "Not yet");
        assert_eq!(counted("9,000", "9,500", 0.1), "9,500");
        assert_eq!(counted("", "3", 0.), "3");
    }

    #[gpui_kit::test]
    fn what_opens_comes_from_nearby_and_ends_where_it_is_without_motion(cx: &mut TestAppContext) {
        let top = |cx: &mut VisualTestContext| cx.debug_bounds("card").expect("the card").top();
        let (_, off) = open(Wish::Off, cx);
        let place = top(off);
        assert_eq!(pass(off, 16), 0, "no frame is asked for, and the wait is said in words");

        let (_, subtle) = open(Wish::Subtle, cx);
        assert_eq!(top(subtle), place, "it only fades");
        assert!(pass(subtle, 16) > 0);
        pass(subtle, 300);
        assert_eq!(pass(subtle, 16), 0);

        let (_, full) = open(Wish::Full, cx);
        let first = top(full);
        assert!(first > place && first <= place + px(8.), "{first} and {place}");
        pass(full, 90);
        let halfway = top(full);
        assert!(halfway < first && halfway > place);
        // Turned off in the middle, it is there.
        full.update(|_, cx| settings::change(cx, |s| s.motion = Wish::Off));
        full.run_until_parked();
        assert_eq!(top(full), place);
        pass(full, 16);
        assert_eq!(pass(full, 16), 0);
    }

    #[gpui_kit::test]
    fn the_mark_of_a_choice_slides_and_a_new_choice_begins_where_it_is(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let motion = Motion(Level::Full);
        let now = cx.executor().now();
        let at = |x: f32| Bounds { origin: point(px(x), px(0.)), size: size(px(20.), px(10.)) };
        let slide = Slide { key: 1, from: at(0.), to: at(100.), run: Run::new(Beat::Mark, now) };
        let halfway = now + Duration::from_millis(40);
        let seen = slide.shown(halfway, motion).origin.x;
        assert!(seen > px(0.) && seen < px(100.));
        let next = Slide {
            key: 2,
            from: slide.shown(halfway, motion),
            to: at(40.),
            run: Run::new(Beat::Mark, halfway),
        };
        assert_eq!(next.shown(halfway, motion).origin.x, seen, "it never jumps back");
        assert_eq!(next.shown(halfway + Beat::Mark.longest(), motion), at(40.));
        assert_eq!(next.shown(halfway, Motion(Level::Subtle)), at(40.));
    }
}
