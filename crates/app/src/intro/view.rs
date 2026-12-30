use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{
    component::{button::ButtonVariants as _, *},
    prelude::FluentBuilder as _,
    *,
};

use super::{
    paint::{Frame, paint},
    scene::{Network, beat, cues, ease_in_out, ease_out, ramp},
};
use crate::{
    audio::{self, Sound},
    motion::{self, Motion},
    settings::Motion as Wish,
    start::Making,
    theme::{MONO, SANS},
    ui::draws_without_a_card,
};

/// The most of the scene that one frame may take. A computer that stalls goes on where it
/// was, and shows all of it.
const LONGEST_STEP: f32 = 0.05;
/// A frame that took longer than this is a slow one, and this many are too many.
const SLOW: f32 = 0.12;
const SLOW_FRAMES: u32 = 5;
/// After so many seconds of thinking about a question the scene behind it comes to rest.
const RESTS: (f32, f32) = (18., 21.);
/// How long the name stays when nothing is asked after it.
const FAREWELL: f32 = 1.4;
/// A window lower than this has a tighter question.
const LOW: f32 = 620.;

actions!(intro, [Advance, Back, Skip, Previous, Next]);

/// What the person told us, to make a first design from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Choices {
    pub making: Making,
    pub place: Place,
    /// Only asked where the system wants less of it.
    pub motion: Wish,
    /// Nobody wanted to be asked, so nothing is made for them either.
    pub skipped: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    Home,
    Shop,
    Office,
    Campus,
    DataCentre,
    Learning,
}

impl Place {
    /// The word stored for this choice.
    pub fn word(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Shop => "shop",
            Self::Office => "office",
            Self::Campus => "campus",
            Self::DataCentre => "data-centre",
            Self::Learning => "learning",
        }
    }

    const ALL: [Self; 6] =
        [Self::Home, Self::Shop, Self::Office, Self::Campus, Self::DataCentre, Self::Learning];

    fn words(self, making: Making) -> (&'static str, &'static str) {
        let racks = making == Making::Racks;
        let pick = |network, rack| if racks { rack } else { network };
        match self {
            Self::Home => {
                ("A home", pick("Wi-Fi, a few computers, maybe a lab", "A small cabinet on the wall"))
            }
            Self::Shop => {
                ("A shop", pick("A router, a till, a printer, a camera", "A small cabinet in the back"))
            }
            Self::Office => {
                ("An office", pick("Switches, phones, printers, guests", "A wall rack in a cupboard"))
            }
            Self::Campus => (
                "Several sites",
                pick("Buildings, floors, links between them", "A small rack at each of them"),
            ),
            Self::DataCentre => {
                ("A data centre", pick("Rows, power, cabling, spines", "A row of full-size racks"))
            }
            Self::Learning => ("I am learning", "Start small and see how it works"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    Light,
    Dark,
    #[default]
    System,
}

impl Look {
    /// The word stored for this choice.
    pub fn word(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }

    /// Reads a stored word. Anything unknown follows the system.
    pub fn from_word(word: &str) -> Self {
        Self::ALL.into_iter().find(|look| look.word() == word).unwrap_or(Self::System)
    }

    const ALL: [Self; 3] = [Self::Light, Self::Dark, Self::System];
}

/// How much may move, as the opening words it. The system has asked for less, and that is the
/// first answer.
const MOTION: [(Wish, &str, &str); 3] = [
    (Wish::System, "Only fades", "As your computer asks. Nothing travels"),
    (Wish::Off, "None at all", "Nothing fades, moves or blinks"),
    (Wish::Full, "All of it", "Things glide to where they go, for a moment"),
];

/// What to make, as the opening words it.
fn making_words(making: Making) -> (&'static str, &'static str) {
    match making {
        Making::Network => ("A network diagram", "What is connected to what"),
        Making::Racks => ("A rack design", "Gear in racks, with power and cables"),
        Making::Both => ("Both together", "One project, seen from two sides"),
        Making::Services => (crate::running::name(), "What runs where, and what stops without it"),
        Making::Floors => ("A floor plan", "Where everything stands in your building"),
    }
}

/// Sent once, when the opening is over or skipped.
pub struct Finished(pub Choices);

/// A fixed instant, for drawing the opening off screen.
#[derive(Clone, Copy)]
pub enum Moment {
    /// Seconds after the spark wakes.
    Scene(f32),
    Question(usize),
}

/// Plays by itself: a spark wakes a network, the network becomes the mark, and the first
/// question comes. A press or a key goes on at once, and is never needed.
pub struct Intro {
    network: Rc<Network>,
    /// Sounds still to come, soonest last. The first launch has none: nobody asked for a
    /// sound yet, and it may be late, or in a meeting. The first answer is the first sound.
    cues: Vec<(f32, Sound)>,
    /// Where the scene is, in seconds after the spark wakes.
    at: f32,
    /// The time, as of this frame.
    now: Instant,
    /// The last frame, once there has been one.
    drawn: Option<Instant>,
    slow_frames: u32,
    /// Nothing moves: the person wants it so, or it would only stutter.
    still: bool,
    /// Whether to ask how much may move.
    asks_motion: bool,
    /// Seen again by someone who knows it. Nothing is asked at the end.
    again: bool,
    asked: Option<Instant>,
    question: usize,
    question_at: Instant,
    choices: Choices,
    focus: FocusHandle,
    frozen: Option<Moment>,
    finished: bool,
}

impl EventEmitter<Finished> for Intro {}

impl Focusable for Intro {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Intro {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.bind_keys([
            KeyBinding::new("enter", Advance, Some("Intro")),
            KeyBinding::new("space", Advance, Some("Intro")),
            KeyBinding::new("alt-left", Back, Some("Intro")),
            KeyBinding::new("backspace", Back, Some("Intro")),
            KeyBinding::new("escape", Skip, Some("Intro")),
            KeyBinding::new("up", Previous, Some("Intro")),
            KeyBinding::new("down", Next, Some("Intro")),
        ]);
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let now = cx.background_executor().now();
        let mut this = Self {
            network: Rc::new(Network::grow(7, 80)),
            cues: Vec::new(),
            at: -beat::WAKE,
            now,
            drawn: None,
            slow_frames: 0,
            still: false,
            asks_motion: motion::is_asked_by_system(cx),
            again: false,
            asked: None,
            question: 0,
            question_at: now,
            choices: Choices::default(),
            focus,
            frozen: None,
            finished: false,
        };
        if !Motion::of(cx).moves() || draws_without_a_card(window) {
            this.rest(window, cx);
        }
        this
    }

    /// The opening for someone who asks to see it again, with its sounds.
    pub fn again(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self::new(window, cx);
        this.again = true;
        this.asked = None;
        if this.still {
            // It only shows the name, for as long as it takes to read.
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs_f32(FAREWELL * 2.)).await;
                let _ = this.update(cx, |this, cx| this.finish(cx));
            })
            .detach();
        } else {
            audio::with(cx, |player| player.prepare());
            this.cues = cues(&this.network).into_iter().rev().collect();
        }
        this
    }

    pub fn frozen(moment: Moment, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self::new(window, cx);
        if let Moment::Question(question) = moment {
            this.question = question;
            this.asks_motion |= question == 2;
        }
        this.frozen = Some(moment);
        this
    }

    pub fn choices(&self) -> Choices {
        self.choices
    }

    /// The question being asked, counting from 0, once there is one.
    pub fn question(&self) -> Option<usize> {
        self.asked.map(|_| self.question)
    }

    fn since(&self, then: Instant) -> f32 {
        self.now.saturating_duration_since(then).as_secs_f32()
    }

    fn long_ago(&self) -> Instant {
        self.now.checked_sub(Duration::from_secs(5)).unwrap_or(self.now)
    }

    /// Moves the scene on by the time since the last frame, and says whether it came too
    /// late too often.
    fn step(&mut self) -> bool {
        let passed = self.drawn.replace(self.now).map_or(0., |last| self.since(last));
        self.at += passed.min(LONGEST_STEP);
        self.slow_frames += u32::from(passed > SLOW);
        self.slow_frames >= SLOW_FRAMES
    }

    /// Plays whatever has come due.
    fn play_cues(&mut self, cx: &App) {
        while let Some((_, sound)) = self.cues.pop_if(|(at, _)| *at <= self.at) {
            audio::play(sound, cx);
        }
    }

    /// The end of the scene without the way there. Nothing moves from here on.
    fn rest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.still = true;
        // By then every ring has faded.
        self.at = beat::DONE + 1.;
        self.cues.clear();
        if self.asked.is_none() && !self.again {
            self.ask(0, window, cx);
            self.asked = Some(self.long_ago());
        }
    }

    fn ask(&mut self, question: usize, window: &mut Window, cx: &mut Context<Self>) {
        // On Linux the system may have said so only a moment after the start.
        self.asks_motion |= motion::is_asked_by_system(cx);
        self.question = question;
        self.now = cx.background_executor().now();
        self.question_at = if self.still { self.long_ago() } else { self.now };
        self.asked.get_or_insert(self.now);
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// A press or a key while the scene plays: straight to what comes after it.
    fn hurry(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.asked.is_some() || self.frozen.is_some() {
            return false;
        }
        self.at = beat::DONE;
        if self.again {
            self.finish(cx);
        } else {
            self.ask(0, window, cx);
        }
        true
    }

    /// The questions there are, in their order. A floor begins with a plan of one's own, so there
    /// is no example to choose for it.
    fn questions(&self) -> Vec<usize> {
        let asked = |question: &usize| match question {
            1 => self.choices.making != Making::Floors,
            2 => self.asks_motion,
            _ => true,
        };
        (0..3).filter(asked).collect()
    }

    /// The question after this one, if there is one, or the one before it.
    fn beside(&self, after: bool) -> Option<usize> {
        let all = self.questions();
        let at = all.iter().position(|q| *q == self.question)?;
        all.get(if after { at + 1 } else { at.checked_sub(1)? }).copied()
    }

    fn advance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.hurry(window, cx) {
        } else if let Some(next) = self.beside(true) {
            self.ask(next, window, cx);
        } else {
            self.finish(cx);
        }
    }

    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(before) = self.beside(false).filter(|_| self.asked.is_some()) {
            self.ask(before, window, cx);
        }
    }

    /// Ends it without an answer. Whoever does not want to be asked finds nothing in their folder
    /// that they did not make.
    fn skip(&mut self, cx: &mut Context<Self>) {
        self.choices.skipped = true;
        self.finish(cx);
    }

    fn finish(&mut self, cx: &mut Context<Self>) {
        if !std::mem::replace(&mut self.finished, true) {
            self.cues.clear();
            audio::with(cx, |player| player.fade_out());
            cx.emit(Finished(self.choices));
        }
    }

    /// Takes the answer above or below the one that is chosen.
    fn move_choice(&mut self, by: isize, cx: &mut Context<Self>) {
        if self.asked.is_none() {
            return;
        }
        let beside = |at: Option<usize>, count: usize| {
            at.unwrap_or(0).saturating_add_signed(by).min(count.saturating_sub(1))
        };
        if self.question == 0 {
            let all = Making::offered(cx);
            let at = all.iter().position(|m| *m == self.choices.making);
            self.choices.making = all[beside(at, all.len())];
        } else if self.question == 2 {
            let at = MOTION.iter().position(|(m, ..)| *m == self.choices.motion);
            self.choices.motion = MOTION[beside(at, MOTION.len())].0;
        } else {
            let at = Place::ALL.iter().position(|p| *p == self.choices.place);
            self.choices.place = Place::ALL[beside(at, Place::ALL.len())];
        }
        audio::play(Sound::Select, cx);
        cx.notify();
    }

    fn frame(&self) -> Frame {
        match self.frozen {
            Some(Moment::Scene(t)) => Frame { t, aside: 0., traffic: 1. },
            Some(Moment::Question(_)) => Frame { t: beat::DONE + 3., aside: 1., traffic: 1. },
            None => {
                let seconds = |then: Instant| self.since(then);
                Frame {
                    t: self.at,
                    aside: self.asked.map_or(0., |at| ease_in_out(ramp(seconds(at), 0., 0.7))),
                    traffic: match self.asked {
                        _ if self.still => 0.,
                        Some(_) => 1. - ramp(seconds(self.question_at), RESTS.0, RESTS.1),
                        None => 1.,
                    },
                }
            }
        }
    }

    fn question_arrival(&self) -> f32 {
        if self.frozen.is_some() {
            return 1.;
        }
        let delay = if self.question == 0 { 0.3 } else { 0. };
        ease_out(ramp(self.since(self.question_at), delay, delay + 0.45))
    }

    fn render_question(&self, height: f32, cx: &mut Context<Self>) -> impl IntoElement {
        // A small screen with a large scale. The button has to be in sight.
        let low = height < LOW;
        let arrival = self.question_arrival();
        let (title, hint) = match self.question {
            0 => (
                "What would you like to make?",
                "Each has a designer of its own. You can use the others later.",
            ),
            2 => (
                "How much may move?",
                "Your computer asks for less motion. You can change this in the settings.",
            ),
            _ => (
                match self.choices.making {
                    Making::Network => "What will you map first?",
                    Making::Racks => "Where will the racks stand?",
                    Making::Both | Making::Floors => "What is it for?",
                    Making::Services => "Where are the machines?",
                },
                "We will set up a first design to match. You can change everything.",
            ),
        };
        let body = match self.question {
            0 => self
                .options(
                    title,
                    Making::offered(cx).into_iter().map(|m| (making_words(m), self.choices.making == m)),
                    low,
                    cx,
                    |this, i, cx| this.choices.making = Making::offered(cx)[i],
                )
                .into_any_element(),
            2 => self
                .options(
                    title,
                    MOTION.map(|(m, name, detail)| ((name, detail), self.choices.motion == m)),
                    low,
                    cx,
                    |this, i, _| this.choices.motion = MOTION[i].0,
                )
                .into_any_element(),
            _ => self
                .options(
                    title,
                    Place::ALL.map(|p| (p.words(self.choices.making), self.choices.place == p)),
                    low,
                    cx,
                    |this, i, _| this.choices.place = Place::ALL[i],
                )
                .into_any_element(),
        };
        let (all, last) = (self.questions(), self.beside(true).is_none());
        let at = all.iter().position(|q| *q == self.question).unwrap_or(0) + 1;
        let count =
            if all.len() > 1 { format!("Welcome · {at} of {}", all.len()) } else { "Welcome".into() };
        let onward = match self.choices.making {
            _ if !last => "Continue",
            Making::Floors => "Choose a floor plan",
            _ => "Open my design",
        };

        div()
            .id("intro-question")
            .absolute()
            .left_0()
            .right_0()
            .top(relative(0.24))
            .max_h(relative(0.74))
            .overflow_y_scroll()
            .flex()
            .justify_center()
            .opacity(arrival)
            .child(
                div()
                    .relative()
                    .top(px(10. * (1. - arrival)))
                    .w(px(460.))
                    .flex()
                    .flex_col()
                    .map(|el| if low { el.px_5().py_3p5().gap_3() } else { el.p_6().gap_5() })
                    .bg(rgb(0x0a0a0a).alpha(0.94))
                    .border_1()
                    .border_color(rgb(0xffffff).alpha(0.12))
                    .rounded(px(6.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(eyebrow(count))
                            .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).child(title))
                            .child(div().text_sm().text_color(rgb(0xa1a1a1)).child(hint)),
                    )
                    .child(body)
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .child(if self.question > 0 {
                                button::Button::new("intro-back")
                                    .custom(wearing(0xf4f4f4, 0x6a6a6a, 0x2a2a2a, cx))
                                    .label("Back")
                                    .on_click(cx.listener(|this, _, window, cx| this.back(window, cx)))
                                    .into_any_element()
                            } else {
                                div().into_any_element()
                            })
                            // A colour of one's own is only a tint of the button, so white is under it.
                            .child(
                                div().rounded(cx.theme().radius).bg(rgb(0xfafafa)).child(
                                    button::Button::new("intro-next")
                                        .custom(wearing(0x0a0a0a, 0xfafafa, 0xe0e0e0, cx))
                                        .debug_selector(|| "intro-next".into())
                                        .label(onward)
                                        .on_click(
                                            cx.listener(|this, _, window, cx| this.advance(window, cx)),
                                        ),
                                ),
                            ),
                    ),
            )
    }

    fn options(
        &self,
        question: &'static str,
        options: impl IntoIterator<Item = ((&'static str, &'static str), bool)>,
        low: bool,
        cx: &mut Context<Self>,
        choose: fn(&mut Self, usize, &App),
    ) -> impl IntoElement {
        let group = div().id("intro-options").role(Role::RadioGroup).aria_label(question);
        let group = group.flex().flex_col().map(|el| if low { el.gap(px(3.)) } else { el.gap_1p5() });
        group.children(options.into_iter().enumerate().map(|(i, ((title, detail), chosen))| {
            div()
                .id(("intro-option", i))
                .debug_selector(move || format!("intro-option-{i}"))
                .role(Role::RadioButton)
                .aria_label(format!("{title}. {detail}"))
                .aria_selected(chosen)
                .cursor_pointer()
                .px_3()
                .map(|el| if low { el.py(px(1.)) } else { el.py_2p5() })
                .flex()
                .items_center()
                .gap_3()
                .border_1()
                .rounded(px(4.))
                .border_color(rgb(0xffffff).alpha(if chosen { 0.55 } else { 0.1 }))
                .when(chosen, |el| el.bg(rgb(0xffffff).alpha(0.06)))
                .hover(|el| el.bg(rgb(0xffffff).alpha(0.05)))
                .child(div().size(px(7.)).flex_none().rounded_full().bg(if chosen {
                    rgb(0x4d8dff)
                } else {
                    rgb(0x3a3a3a)
                }))
                .child(div().flex_none().font_weight(FontWeight::MEDIUM).child(title))
                .child(div().ml_auto().min_w_0().truncate().text_sm().text_color(rgb(0x8a8a8a)).child(detail))
                // Pressing an answer is an answer.
                .on_click(cx.listener(move |this, _, window, cx| {
                    choose(this, i, cx);
                    audio::play(Sound::Select, cx);
                    this.advance(window, cx);
                }))
        }))
    }
}

/// How a button looks here. The opening is dark whatever the system wants, and the usual buttons
/// would be black on black where that is light.
fn wearing(words: u32, ground: u32, under_the_mouse: u32, cx: &App) -> button::ButtonCustomVariant {
    button::ButtonCustomVariant::new(cx)
        .foreground(rgb(words).into())
        .color(rgb(ground).into())
        .hover(rgb(under_the_mouse).into())
        .active(rgb(under_the_mouse).into())
}

fn eyebrow(text: impl Into<SharedString>) -> impl IntoElement {
    div()
        .font_family(MONO)
        .text_size(px(10.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(0x8a8a8a))
        .child(text.into().to_uppercase())
}

impl Render for Intro {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.now = cx.background_executor().now();
        if self.frozen.is_none() && !self.still {
            // On Linux the system says that it wants less motion a moment after the start.
            if self.step() || !Motion::of(cx).moves() {
                self.rest(window, cx);
            }
            self.play_cues(cx);
            let over = self.at >= beat::DONE + if self.again { FAREWELL } else { 0. };
            if over && self.asked.is_none() && !self.finished {
                motion::next_in(window, cx, |this, window, cx| {
                    this.hurry(window, cx);
                });
            }
            // What asks for no frame costs nothing, so the last ones say so.
            if !self.still && self.frame().traffic > 0. {
                motion::go_on(window);
            }
        }

        let frame = self.frame();
        let network = self.network.clone();
        let asking = self.asked.is_some() || matches!(self.frozen, Some(Moment::Question(_)));
        let named = ease_out(ramp(frame.t, beat::NAME, beat::NAME + 0.6)) * (1. - ramp(frame.aside, 0., 0.4));

        div()
            .id("intro")
            .key_context("Intro")
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(rgb(0x050505))
            .text_color(rgb(0xf4f4f4))
            .font_family(SANS)
            .on_action(cx.listener(|this, _: &Advance, window, cx| {
                // On a button, the key is for that button.
                if this.focus.is_focused(window) { this.advance(window, cx) } else { cx.propagate() }
            }))
            .on_action(cx.listener(|this, _: &Previous, _, cx| this.move_choice(-1, cx)))
            .on_action(cx.listener(|this, _: &Next, _, cx| this.move_choice(1, cx)))
            .on_action(cx.listener(|this, _: &Back, window, cx| this.back(window, cx)))
            .on_action(cx.listener(|this, _: &Skip, window, cx| {
                if !this.hurry(window, cx) {
                    this.skip(cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.hurry(window, cx);
                }),
            )
            .child(
                canvas(|_, _, _| (), move |bounds, _, window, _| paint(&network, frame, bounds, window))
                    .absolute()
                    .inset_0()
                    .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(relative(0.52))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_2()
                    .opacity(named)
                    .child(
                        div()
                            .relative()
                            .top(px(10. * (1. - named)))
                            .text_size(px(40.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("NexMap"),
                    )
                    .child(div().text_color(rgb(0xa1a1a1)).child("Draw your network. See it think.")),
            )
            .when(asking, |el| {
                el.child(self.render_question(f32::from(window.viewport_size().height), cx)).child(
                    div().absolute().bottom_6().right_6().opacity(self.question_arrival()).child(
                        button::Button::new("intro-skip")
                            .custom(wearing(0xf4f4f4, 0x050505, 0x1c1c1c, cx))
                            .small()
                            .label("Skip")
                            .tooltip("Start with a small home network")
                            .on_click(cx.listener(|this, _, _, cx| this.skip(cx))),
                    ),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui_kit::{Entity, TestAppContext, VisualTestContext};

    use super::{Choices, Intro, Making, Place, Wish};

    fn open(cx: &mut TestAppContext, still: bool) -> (Entity<Intro>, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_reduce_motion(still);
        });
        cx.add_window_view(Intro::new)
    }

    /// Draws frames so many milliseconds apart, for as long as any are asked for. Returns how
    /// many there were.
    fn frames(cx: &mut VisualTestContext, apart: u64, most: usize) -> usize {
        for n in 0..most {
            cx.run_until_parked();
            if cx.update(|window, cx| window.simulate_next_frame(cx)) == 0 {
                return n;
            }
            cx.executor().advance_clock(Duration::from_millis(apart));
        }
        most
    }

    #[gpui_kit::test]
    fn the_first_question_comes_by_itself_in_about_four_seconds(cx: &mut TestAppContext) {
        let (intro, cx) = open(cx, false);
        frames(cx, 20, 180);
        assert_eq!(intro.read_with(cx, |i, _| i.question()), None, "after 3.6 seconds");
        frames(cx, 20, 30);
        assert_eq!(intro.read_with(cx, |i, _| i.question()), Some(0), "after 4.2 seconds");
    }

    #[gpui_kit::test]
    fn any_key_goes_on_and_three_make_a_design(cx: &mut TestAppContext) {
        for key in ["enter", "space", "escape"] {
            let (intro, cx) = open(cx, false);
            frames(cx, 20, 10);
            cx.simulate_keystrokes(key);
            assert_eq!(intro.read_with(cx, |i, _| i.question()), Some(0), "{key}");
            cx.simulate_keystrokes("enter enter");
            assert!(intro.read_with(cx, |i, _| i.finished), "{key}");
            assert_eq!(intro.read_with(cx, |i, _| i.choices()), Choices::default());
        }
    }

    #[gpui_kit::test]
    fn the_arrow_keys_choose_and_going_back_keeps_the_answer(cx: &mut TestAppContext) {
        let (intro, cx) = open(cx, true);
        cx.simulate_keystrokes("down enter down down down down down down alt-left enter");
        let chosen = Choices { making: Making::Racks, place: Place::Learning, ..Default::default() };
        assert_eq!(intro.read_with(cx, |i, _| (i.choices(), i.question())), (chosen, Some(1)));
    }

    #[gpui_kit::test]
    fn how_much_may_move_is_asked_only_where_the_system_wants_less(cx: &mut TestAppContext) {
        let (intro, cx) = open(cx, true);
        cx.simulate_keystrokes("enter enter");
        assert_eq!(intro.read_with(cx, |i, _| (i.question(), i.finished)), (Some(2), false));
        cx.simulate_keystrokes("down enter");
        assert!(intro.read_with(cx, |i, _| i.finished && i.choices().motion == Wish::Off));
    }

    /// Nothing is made ready for a floor, so nothing is asked about it.
    #[gpui_kit::test]
    fn a_floor_plan_needs_one_answer_and_no_file_comes_of_skipping(cx: &mut TestAppContext) {
        let (intro, cx) = open(cx, true);
        intro.update(cx, |i, _| i.asks_motion = false);
        let floors = |i: &Intro| (i.finished, i.choices().making == Making::Floors && !i.choices().skipped);
        cx.simulate_keystrokes("down down down down");
        assert_eq!(intro.read_with(cx, |i, _| floors(i)), (false, true), "it is the last");
        cx.simulate_keystrokes("enter");
        assert_eq!(intro.read_with(cx, |i, _| floors(i)), (true, true));

        let (intro, cx) = open(cx, true);
        cx.simulate_keystrokes("down down down down enter");
        assert_eq!(intro.read_with(cx, |i, _| i.question()), Some(2), "how much may move");
        cx.simulate_keystrokes("alt-left");
        assert_eq!(intro.read_with(cx, |i, _| i.question()), Some(0));
        cx.simulate_keystrokes("escape");
        assert_eq!(intro.read_with(cx, |i, _| floors(i)), (true, false));
    }

    #[gpui_kit::test]
    fn a_stall_skips_nothing_and_a_slow_computer_is_not_kept_waiting(cx: &mut TestAppContext) {
        let (intro, cx) = open(cx, false);
        frames(cx, 20, 10);
        let before = intro.read_with(cx, |i, _| i.at);
        cx.executor().advance_clock(Duration::from_secs(3));
        frames(cx, 20, 2);
        let after = intro.read_with(cx, |i, _| i.at);
        assert!(after - before < 0.2, "from {before} to {after}");

        let (intro, cx) = open(cx, false);
        frames(cx, 400, 12);
        assert_eq!(intro.read_with(cx, |i, _| i.question()), Some(0));
        assert!(intro.read_with(cx, |i, _| i.still));
    }

    #[gpui_kit::test]
    fn at_rest_it_asks_for_no_frame(cx: &mut TestAppContext) {
        // Without motion, and without a graphics card, from the first question on.
        let (intro, cx) = open(cx, true);
        assert_eq!(intro.read_with(cx, |i, _| i.question()), Some(0));
        frames(cx, 20, 3);
        cx.executor().advance_clock(Duration::from_secs(5));
        assert_eq!(frames(cx, 20, 50), 0);
        // With one, after some time without an answer.
        let (_, cx) = open(cx, false);
        assert!(frames(cx, 50, 1000) < 600);
    }

    #[gpui_kit::test]
    fn seen_again_it_asks_nothing(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (intro, cx) = cx.add_window_view(Intro::again);
        frames(cx, 20, 280);
        assert!(intro.read_with(cx, |i, _| i.finished && i.question().is_none()));
    }
}
